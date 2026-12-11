//! 滚动物理：速度采样、橡皮筋、摩擦衰减与回弹。
//!
//! 逻辑偏移仍由 GPUI 的 `overflow_*_scroll` 持有并夹紧
//! （`crates/gpui-pre/gpui/src/elements/div.rs` 的 `clamp_scroll_position` 把偏移
//! 限制在 `[-max_offset, 0]`），越界量到不了布局层。因此本模块只计算
//! **渲染层**的视觉偏移与惯性速度，几何、命中与滚动条永远读逻辑偏移。
//!
//! 每个轴维护一个未夹紧的 `virtual` 位置：事件与惯性都只累加它，夹紧结果与
//! 越界量由它派生。这样越界、反向回拉和回弹都不需要和 GPUI 抢写偏移。
//! 所有参数来自 `UiMotion` 令牌，不在此写死。

use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

use gpui::{SpringConfig, SpringState, TouchPhase};
use oxideterm_theme::UiMotion;

/// 大于该像素差才认为逻辑偏移被外部来源改动过，需要重新对齐。
const RESYNC_THRESHOLD: f32 = 0.5;
/// 回弹弹簧的收敛阈值（像素）。
const BOUNCE_EPSILON: f32 = 0.01;
/// 六个时间常数把加速与减速摊在档位窗口内，与 `crate::motion` 同一取法。
const SETTLE_RESPONSE: f32 = 6.0;
/// 动量型交互（甩动、回弹）允许的极轻过冲上限，见 `detail/动效.md` §7.3。
const BOUNCE_DAMPING_RATIO: f32 = 0.9;

/// 当前动效令牌的快照。
///
/// 滚动容器是叶子元素，42 个调用点无法各自携带 `ThemeTokens`；与
/// `crate::modal::set_tauri_backdrop_blur_allowed` 同理，由工作区在令牌变化时写入
/// 一次，所有滚动区读取同一份快照，避免「有的滚动区响应档位、有的不响应」。
static SCROLL_MOTION: Mutex<UiMotion> = Mutex::new(UiMotion::normal());

pub fn set_scroll_motion(motion: UiMotion) {
    if let Ok(mut current) = SCROLL_MOTION.lock() {
        *current = motion;
    }
}

pub fn scroll_motion() -> UiMotion {
    SCROLL_MOTION
        .lock()
        .map(|motion| *motion)
        .unwrap_or_else(|poisoned| **poisoned.get_ref())
}

/// 橡皮筋位移：越界量 `e` 经 `(e·d·c)/(d + c·e)` 衰减。
///
/// `d` 是视口长度，`c` 是跟手系数。函数对 `e` 单调递增、导数递减且严格小于
/// `d·c`，因此越界再多也不会把内容拉出视口。
pub fn rubber_band_offset(excess: f32, viewport: f32, coefficient: f32) -> f32 {
    if excess <= 0.0 || viewport <= 0.0 || coefficient <= 0.0 {
        return 0.0;
    }
    (excess * viewport * coefficient) / (viewport + coefficient * excess)
}

/// 带符号的橡皮筋：符号跟随越界方向。
pub fn rubber_band_signed(excess: f32, viewport: f32, coefficient: f32) -> f32 {
    if excess < 0.0 {
        -rubber_band_offset(-excess, viewport, coefficient)
    } else {
        rubber_band_offset(excess, viewport, coefficient)
    }
}

/// 摩擦衰减：`v ← v · exp(-k · dt)`，与帧率无关。
pub fn decay_velocity(velocity: f32, friction_per_second: f32, dt: f32) -> f32 {
    velocity * (-friction_per_second * dt).exp()
}

/// 惯性速度在 `horizon` 内累计走过的距离，即 `v/k · (1 - exp(-k·t))` 的解析积分。
pub fn projected_travel(velocity: f32, friction_per_second: f32, horizon: f32) -> f32 {
    if friction_per_second <= 0.0 {
        return velocity * horizon;
    }
    velocity / friction_per_second * (1.0 - (-friction_per_second * horizon).exp())
}

/// 投射落点：甩动结束的位置由速度与衰减时间决定，而不是固定一页。
pub fn projected_landing(
    position: f32,
    velocity: f32,
    friction_per_second: f32,
    horizon: f32,
) -> f32 {
    position + projected_travel(velocity, friction_per_second, horizon)
}

/// 最近时间窗口内的速度采样（像素/秒）。
#[derive(Clone, Debug, Default)]
pub struct ScrollVelocitySampler {
    samples: VecDeque<(Instant, f32)>,
}

impl ScrollVelocitySampler {
    pub fn record(&mut self, now: Instant, delta: f32, window: Duration) {
        self.samples.push_back((now, delta));
        self.trim(now, window);
    }

    /// 窗口内位移除以窗口内真实跨度；单个抖动事件不会把速度放大成尖峰。
    pub fn velocity(&mut self, now: Instant, window: Duration) -> f32 {
        self.trim(now, window);
        let (Some((first, _)), Some((last, _))) = (self.samples.front(), self.samples.back()) else {
            return 0.0;
        };
        let total: f32 = self.samples.iter().map(|(_, delta)| delta).sum();
        let elapsed = last.saturating_duration_since(*first).as_secs_f32();
        if elapsed <= 0.0 {
            // 单点样本没有时间跨度：用窗口长度兜底，而不是除零。
            return total / window.as_secs_f32().max(0.001);
        }
        total / elapsed
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    fn trim(&mut self, now: Instant, window: Duration) {
        while let Some((at, _)) = self.samples.front() {
            if now.saturating_duration_since(*at) > window {
                self.samples.pop_front();
            } else {
                break;
            }
        }
    }
}

/// 判定一段连续滚动事件是否来自系统惯性投递。
///
/// macOS 触控板的惯性由 AppKit 拆成多次普通滚动事件，速度逐次递减。若再自算
/// 一层衰减就是双倍惯性，因此只在确认没有系统惯性时才补足。
#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollMomentumDetector {
    previous: Option<(Instant, f32)>,
    momentum: bool,
}

impl ScrollMomentumDetector {
    /// 记录一次事件，返回该事件是否属于系统惯性。
    ///
    /// `started` 为真（手势起始相位）时立即结束判定：新手势必须能接管。
    pub fn observe(
        &mut self,
        now: Instant,
        speed: f32,
        started: bool,
        handoff_gap: Duration,
    ) -> bool {
        let momentum = match self.previous {
            Some((at, previous_speed))
                if !started
                    && now.saturating_duration_since(at) < handoff_gap
                    && speed < previous_speed =>
            {
                // 间隔内速度持续递减：系统已接管，用户手指不再产生位移。
                true
            }
            Some(_) if started => false,
            Some(_) => self.momentum && speed <= f32::EPSILON,
            None => false,
        };
        self.previous = Some((now, speed));
        self.momentum = momentum;
        momentum
    }

    pub fn is_momentum(&self) -> bool {
        self.momentum
    }

    pub fn reset(&mut self) {
        self.previous = None;
        self.momentum = false;
    }
}

/// 滚动物理参数，统一从 `UiMotion` 派生。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollPhysicsOptions {
    pub rubber_band_coefficient: f32,
    pub friction_per_second: f32,
    pub velocity_window: Duration,
    pub projection_horizon: Duration,
    pub snap_velocity_threshold: f32,
    pub momentum_handoff_gap: Duration,
    pub inertia_stop_velocity: f32,
}

impl ScrollPhysicsOptions {
    pub fn from_motion(motion: UiMotion) -> Self {
        Self {
            rubber_band_coefficient: motion.scroll_rubber_band_coefficient,
            friction_per_second: motion.scroll_friction_per_second,
            velocity_window: Duration::from_millis(motion.scroll_velocity_window_ms),
            projection_horizon: Duration::from_millis(motion.scroll_projection_decay_ms),
            snap_velocity_threshold: motion.scroll_snap_velocity_threshold,
            momentum_handoff_gap: Duration::from_millis(motion.scroll_momentum_handoff_gap_ms),
            inertia_stop_velocity: motion.scroll_inertia_stop_velocity,
        }
    }

    /// 速度是否足以产生惯性：低于阈值视为精确停靠。
    pub fn projects(self, velocity: f32) -> bool {
        velocity.abs() >= self.snap_velocity_threshold
    }
}

/// 回弹弹簧：临界阻尼偏欠，只允许极轻过冲，不出现多次可见振荡。
pub fn bounce_spring_config(motion: UiMotion) -> SpringConfig {
    let seconds = (motion.normal_duration_ms as f32 / 1000.0).max(0.001);
    let frequency = SETTLE_RESPONSE / seconds;
    SpringConfig::new(
        frequency * frequency,
        2.0 * frequency * BOUNCE_DAMPING_RATIO,
        1.0,
    )
}

/// 单轴一次事件的渲染结果。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollAxisOutcome {
    /// 渲染层视觉偏移。
    pub visual: f32,
}

/// 单个轴向的越界与位置状态。
///
/// `virtual_position` 是未夹紧的内容位置；夹紧值与越界量都从它派生，
/// 因此反向回拉会自然消耗越界量，无需与 GPUI 争抢偏移写权。
#[derive(Clone, Debug, Default)]
pub struct ScrollAxisPhysics {
    virtual_position: f32,
    excess: f32,
    visual: f32,
    spring: SpringState,
    sampler: ScrollVelocitySampler,
    max: f32,
    viewport: f32,
    coefficient: f32,
    /// 手势已结束才允许回弹；拖动中内容应停在越界处跟手。
    released: bool,
}

impl ScrollAxisPhysics {
    pub fn visual(&self) -> f32 {
        self.visual
    }

    pub fn excess(&self) -> f32 {
        self.excess
    }

    /// 夹紧后的逻辑位置（内容坐标，`0..=max`）。
    pub fn position(&self) -> f32 {
        self.virtual_position.clamp(0.0, self.max)
    }

    pub fn max(&self) -> f32 {
        self.max
    }

    pub fn is_bouncing(&self) -> bool {
        self.excess != 0.0 || self.spring.velocity != 0.0
    }

    /// 是否还需要继续驱动帧：只有松开后才回弹，拖动中停在越界处。
    pub fn needs_frame(&self) -> bool {
        self.released && self.is_bouncing()
    }

    pub fn velocity(&mut self, now: Instant, window: Duration) -> f32 {
        self.sampler.velocity(now, window)
    }

    pub fn set_released(&mut self, released: bool) {
        if released && !self.released {
            // 松手：以当前越界量为起点、零初速度回弹。
            self.spring = SpringState {
                position: self.excess,
                velocity: 0.0,
            };
        }
        self.released = released;
    }

    pub fn clear_excess(&mut self) {
        self.virtual_position = self.position();
        self.excess = 0.0;
        self.visual = 0.0;
        self.spring = SpringState::default();
    }

    pub fn reset(&mut self) {
        self.virtual_position = 0.0;
        self.clear_excess();
        self.sampler.clear();
    }

    /// 外部来源（滚动条拖拽、键盘、程序化滚动）改了逻辑偏移：直接对齐。
    pub fn sync(&mut self, position: f32, max: f32, viewport: f32) {
        self.max = max.max(0.0);
        self.viewport = viewport;
        self.virtual_position = position.clamp(0.0, self.max);
        self.clear_excess();
    }

    /// 应用一次滚动位移（正值向内容末端滚动）。
    pub fn integrate(
        &mut self,
        now: Instant,
        delta: f32,
        max: f32,
        viewport: f32,
        coefficient: f32,
        window: Duration,
    ) -> ScrollAxisOutcome {
        self.max = max.max(0.0);
        self.viewport = viewport;
        self.coefficient = coefficient;
        self.sampler.record(now, delta, window);
        self.virtual_position += delta;
        self.refresh_visual();
        ScrollAxisOutcome {
            visual: self.visual,
        }
    }

    /// 惯性推进一帧：返回剩余速度（撞到边界时归零并转成回弹）。
    pub fn advance_inertia(&mut self, velocity: f32, dt: f32) -> f32 {
        self.virtual_position += velocity * dt;
        self.refresh_visual();
        if self.excess != 0.0 {
            // 位置被夹住：动能交给回弹弹簧。
            return 0.0;
        }
        velocity
    }

    /// 推进一帧回弹，返回是否仍在运动。
    pub fn step_spring(&mut self, config: SpringConfig, dt: f32, reduced: bool) -> bool {
        if reduced {
            self.clear_excess();
            return false;
        }
        if !self.released || !self.is_bouncing() {
            return false;
        }
        if self.spring.position == 0.0 && self.spring.velocity == 0.0 {
            // 惯性撞边时弹簧才第一次启动：以当前越界量为起点，否则会从 0 直接判定收敛。
            self.spring.position = self.excess;
        }
        let boundary = self.position();
        let next = config.step(self.spring, 0.0, dt);
        self.spring = next;
        self.excess = next.position;
        self.virtual_position = boundary + self.excess;
        self.visual = -rubber_band_signed(self.excess, self.viewport, self.coefficient);
        if config.is_settled(next, 0.0, BOUNCE_EPSILON) {
            self.clear_excess();
            false
        } else {
            true
        }
    }

    fn refresh_visual(&mut self) {
        let clamped = self.position();
        self.excess = self.virtual_position - clamped;
        self.visual = if self.excess == 0.0 {
            self.spring = SpringState::default();
            0.0
        } else {
            // 越界时内容要向滚动方向让位，故取反。
            -rubber_band_signed(self.excess, self.viewport, self.coefficient)
        };
    }
}

/// 一帧的推进结果。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollPhysicsStep {
    /// 写回 `ScrollHandle` 的逻辑偏移（负向平移，已夹紧）。
    pub offset: Option<(f32, f32)>,
    /// 下一帧是否仍需驱动。
    pub keep_going: bool,
}

/// 一次滚动事件的物理响应。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollPhysicsResponse {
    /// 渲染层视觉偏移（只作用于内容，不参与几何）。
    pub visual: (f32, f32),
    /// 越界时把逻辑偏移钉回边界（负向平移）；正常滚动为 `None`，不抢 GPUI 的偏移管理。
    pub offset: Option<(f32, f32)>,
    /// 是否需要在下一帧继续驱动惯性或回弹。
    pub needs_frame: bool,
}

/// 单个滚动区的物理状态，生命周期与 `ScrollHandle` 一致。
#[derive(Clone, Debug)]
pub struct ScrollPhysics {
    options: ScrollPhysicsOptions,
    motion: UiMotion,
    vertical: ScrollAxisPhysics,
    horizontal: ScrollAxisPhysics,
    detector: ScrollMomentumDetector,
    inertia: (f32, f32),
    last_step: Option<Instant>,
    /// 已有在途帧回调：滚动事件每帧可能有多个，不能各调度一帧。
    frame_pending: bool,
}

impl ScrollPhysics {
    pub fn new(motion: UiMotion) -> Self {
        Self {
            options: ScrollPhysicsOptions::from_motion(motion),
            motion,
            vertical: ScrollAxisPhysics::default(),
            horizontal: ScrollAxisPhysics::default(),
            detector: ScrollMomentumDetector::default(),
            inertia: (0.0, 0.0),
            last_step: None,
            frame_pending: false,
        }
    }

    /// 申请推进一帧：已有在途回调时返回 `false`，避免堆叠帧任务。
    pub fn begin_frame(&mut self) -> bool {
        if self.frame_pending {
            return false;
        }
        self.frame_pending = true;
        true
    }

    /// 一帧结束：清掉在途标记，`keep_going` 为真时由调用方再次申请。
    pub fn end_frame(&mut self) -> bool {
        self.frame_pending = false;
        self.is_animating()
    }

    pub fn set_motion(&mut self, motion: UiMotion) {
        self.motion = motion;
        self.options = ScrollPhysicsOptions::from_motion(motion);
        if !motion.enabled || !motion.spatial_enabled {
            self.reset();
        }
    }

    pub fn motion_enabled(&self) -> bool {
        self.motion.enabled
    }

    pub fn options(&self) -> ScrollPhysicsOptions {
        self.options
    }

    /// 渲染层视觉偏移。
    pub fn visual(&self) -> (f32, f32) {
        (self.horizontal.visual(), self.vertical.visual())
    }

    pub fn is_animating(&self) -> bool {
        self.inertia != (0.0, 0.0) || self.vertical.needs_frame() || self.horizontal.needs_frame()
    }

    pub fn reset(&mut self) {
        self.vertical.reset();
        self.horizontal.reset();
        self.detector.reset();
        self.inertia = (0.0, 0.0);
        self.last_step = None;
        self.frame_pending = false;
    }

    /// 偏移被外部来源改动（拖拽滚动条、键盘、程序化滚动）时对齐。
    pub fn reconcile(&mut self, offset: (f32, f32), max: (f32, f32), viewport: (f32, f32)) {
        self.reconcile_axis_vertical(offset.1, max.1, viewport.1);
        self.reconcile_axis_horizontal(offset.0, max.0, viewport.0);
    }

    fn reconcile_axis_vertical(&mut self, offset: f32, max: f32, viewport: f32) {
        let position = -offset;
        if self.vertical.excess() == 0.0
            && (self.vertical.position() - position).abs() > RESYNC_THRESHOLD
        {
            self.vertical.sync(position, max, viewport);
            self.inertia.1 = 0.0;
        }
    }

    fn reconcile_axis_horizontal(&mut self, offset: f32, max: f32, viewport: f32) {
        let position = -offset;
        if self.horizontal.excess() == 0.0
            && (self.horizontal.position() - position).abs() > RESYNC_THRESHOLD
        {
            self.horizontal.sync(position, max, viewport);
            self.inertia.0 = 0.0;
        }
    }

    /// 处理一次滚动事件。
    ///
    /// `delta` 是本次位移（GPUI 语义：正值向内容末端滚动），`max_offset` 是
    /// 最大可滚动量，`viewport` 是滚动区尺寸。逻辑偏移始终由 GPUI 持有，
    /// 本方法只更新物理状态。
    #[allow(clippy::too_many_arguments)]
    pub fn observe(
        &mut self,
        now: Instant,
        delta: (f32, f32),
        max_offset: (f32, f32),
        viewport: (f32, f32),
        touch_phase: TouchPhase,
        precise: bool,
    ) -> ScrollPhysicsResponse {
        if !self.motion.enabled {
            return ScrollPhysicsResponse::default();
        }
        let started = matches!(touch_phase, TouchPhase::Started);
        // 鼠标滚轮没有手势相位，每个刻度都是独立投递，直接视为已松开；
        // 触控板只有 Ended / Cancelled 才算松手，拖动中内容应停在越界处跟手。
        let released = !precise || matches!(touch_phase, TouchPhase::Ended | TouchPhase::Cancelled);
        self.vertical.set_released(released);
        self.horizontal.set_released(released);

        if !self.motion.spatial_enabled {
            // Reduced 档取消位移与惯性：橡皮筋退化为直接夹紧。
            self.vertical.clear_excess();
            self.horizontal.clear_excess();
            self.inertia = (0.0, 0.0);
            return ScrollPhysicsResponse::default();
        }

        let speed = delta.0.abs().max(delta.1.abs())
            / (self.options.velocity_window.as_secs_f32() / 4.0).max(0.001);
        let momentum = self
            .detector
            .observe(now, speed, started, self.options.momentum_handoff_gap);

        let coefficient = self.options.rubber_band_coefficient;
        self.vertical.integrate(
            now,
            delta.1,
            max_offset.1,
            viewport.1,
            coefficient,
            self.options.velocity_window,
        );
        self.horizontal.integrate(
            now,
            delta.0,
            max_offset.0,
            viewport.0,
            coefficient,
            self.options.velocity_window,
        );

        // 只在滚轮上补足摩擦衰减；触控板惯性由 AppKit 投递，不能再叠一层。
        let velocity_y = self.vertical.velocity(now, self.options.velocity_window);
        let velocity_x = self.horizontal.velocity(now, self.options.velocity_window);
        self.inertia = if precise || momentum {
            (0.0, 0.0)
        } else if self.options.projects(velocity_x) || self.options.projects(velocity_y) {
            (velocity_x, velocity_y)
        } else {
            (0.0, 0.0)
        };
        self.last_step = Some(now);

        ScrollPhysicsResponse {
            visual: self.visual(),
            // 只有越界时才由本模块接管偏移：把逻辑位置钉在边界，越界量全部留在
            // 渲染偏移里，反向回拉才能原路消耗而不让内容跳。正常滚动不写回，
            // 避免和 GPUI 自己的偏移管理互相覆盖。
            offset: (self.vertical.excess() != 0.0 || self.horizontal.excess() != 0.0)
                .then(|| (-self.horizontal.position(), -self.vertical.position())),
            needs_frame: self.is_animating(),
        }
    }

    /// 推进一帧：先走惯性，撞到边界转橡皮筋，最后用弹簧回弹。
    pub fn step(&mut self, now: Instant, reduced: bool) -> ScrollPhysicsStep {
        let dt = self
            .last_step
            .map(|last| now.saturating_duration_since(last).as_secs_f32())
            .unwrap_or(0.0)
            // 掉帧或挂起后不能一步跳很远：单帧最多按 30fps 推进。
            .min(1.0 / 30.0);
        self.last_step = Some(now);
        if dt <= 0.0 {
            return ScrollPhysicsStep::default();
        }
        if reduced {
            self.reset();
            return ScrollPhysicsStep::default();
        }

        let config = bounce_spring_config(self.motion);
        let mut offset = None;
        if self.inertia != (0.0, 0.0) {
            let vx = self.horizontal.advance_inertia(self.inertia.0, dt);
            let vy = self.vertical.advance_inertia(self.inertia.1, dt);
            let mut vx = decay_velocity(vx, self.options.friction_per_second, dt);
            let mut vy = decay_velocity(vy, self.options.friction_per_second, dt);
            if vx.abs() < self.options.inertia_stop_velocity {
                vx = 0.0;
            }
            if vy.abs() < self.options.inertia_stop_velocity {
                vy = 0.0;
            }
            self.inertia = (vx, vy);
            offset = Some((-self.horizontal.position(), -self.vertical.position()));
        }

        let vertical = self.vertical.step_spring(config, dt, reduced);
        let horizontal = self.horizontal.step_spring(config, dt, reduced);
        ScrollPhysicsStep {
            offset,
            keep_going: vertical || horizontal || self.inertia != (0.0, 0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEWPORT: f32 = 400.0;
    const MAX: f32 = 400.0;

    fn options() -> ScrollPhysicsOptions {
        ScrollPhysicsOptions::from_motion(UiMotion::normal())
    }

    #[test]
    fn rubber_band_grows_monotonically_and_stays_inside_the_viewport() {
        let coefficient = options().rubber_band_coefficient;
        let mut previous = 0.0;
        let mut previous_increment = f32::INFINITY;
        for step in 1..=200 {
            let excess = step as f32 * 10.0;
            let offset = rubber_band_offset(excess, VIEWPORT, coefficient);
            let increment = offset - previous;
            // 单调递增但增量递减：越拉越「紧」，且永远小于 d·c。
            assert!(offset > previous, "offset must grow with excess: {excess}");
            assert!(increment < previous_increment, "increments must shrink");
            assert!(offset < VIEWPORT, "offset must stay inside the viewport");
            previous = offset;
            previous_increment = increment;
        }
    }

    #[test]
    fn rubber_band_keeps_the_sign_of_the_excess() {
        let coefficient = options().rubber_band_coefficient;
        assert!(rubber_band_signed(-50.0, VIEWPORT, coefficient) < 0.0);
        assert!(rubber_band_signed(50.0, VIEWPORT, coefficient) > 0.0);
        assert_eq!(rubber_band_signed(0.0, VIEWPORT, coefficient), 0.0);
    }

    #[test]
    fn projected_travel_matches_the_stepped_decay() {
        let friction = options().friction_per_second;
        let velocity = 1000.0;
        let horizon = 0.3;
        let analytic = projected_travel(velocity, friction, horizon);

        let dt: f32 = 1.0 / 120.0;
        let (mut stepped, mut v, mut elapsed) = (0.0, velocity, 0.0);
        while elapsed < horizon {
            let step = dt.min(horizon - elapsed);
            let next = decay_velocity(v, friction, step);
            // 一阶欧拉在 120Hz 下会高估约 2.5%，用梯形积分才能判定解析式本身。
            stepped += (v + next) * 0.5 * step;
            v = next;
            elapsed += step;
        }
        assert!((stepped - analytic).abs() < 0.5, "{stepped} vs {analytic}");
        assert!(analytic < velocity * horizon, "friction must shorten travel");
        assert_eq!(
            projected_landing(100.0, velocity, friction, horizon),
            100.0 + analytic
        );
    }

    #[test]
    fn velocity_sampler_discards_samples_outside_the_window() {
        let mut sampler = ScrollVelocitySampler::default();
        let start = Instant::now();
        let window = Duration::from_millis(80);
        sampler.record(start, 10.0, window);
        // 窗口外的旧样本必须被丢弃，否则停止后的残余速度会继续推动惯性。
        sampler.record(start + Duration::from_millis(200), 4.0, window);
        let velocity = sampler.velocity(start + Duration::from_millis(200), window);
        assert!((velocity - 4.0 / window.as_secs_f32()).abs() < 1e-3);
    }

    #[test]
    fn momentum_detector_hands_the_gesture_back_to_the_user() {
        let mut detector = ScrollMomentumDetector::default();
        let gap = Duration::from_millis(50);
        let start = Instant::now();
        assert!(!detector.observe(start, 900.0, false, gap));
        assert!(detector.observe(start + Duration::from_millis(10), 600.0, false, gap));
        assert!(detector.observe(start + Duration::from_millis(20), 300.0, false, gap));
        // 新手势的起始相位必须立刻结束惯性判定。
        assert!(!detector.observe(start + Duration::from_millis(30), 1000.0, true, gap));
        assert!(!detector.is_momentum());
    }

    #[test]
    fn overshoot_accumulates_and_reversal_consumes_it_before_moving() {
        let mut axis = ScrollAxisPhysics::default();
        let now = Instant::now();
        let window = options().velocity_window;
        axis.sync(MAX, MAX, VIEWPORT);

        // 已经贴住末端后再滚 60：逻辑位置不动，越界量只进入渲染偏移。
        axis.integrate(now, 60.0, MAX, VIEWPORT, 0.55, window);
        assert_eq!(axis.position(), MAX);
        assert!((axis.excess() - 60.0).abs() < 0.001);
        assert!(axis.visual() < 0.0, "content must yield against the pull");
        let visual = axis.visual();

        // 反向 30px 先原路消耗越界量，逻辑位置保持不动。
        axis.integrate(now, -30.0, MAX, VIEWPORT, 0.55, window);
        assert_eq!(axis.position(), MAX);
        assert!((axis.excess() - 30.0).abs() < 0.001);
        assert!(axis.visual() > visual, "the pull must relax");
    }

    #[test]
    fn external_offset_changes_resync_instead_of_creating_overshoot() {
        let mut physics = ScrollPhysics::new(UiMotion::normal());
        let now = Instant::now();
        physics.observe(
            now,
            (0.0, 40.0),
            (0.0, MAX),
            (600.0, VIEWPORT),
            TouchPhase::Moved,
            true,
        );
        // 滚动条拖拽把逻辑偏移改到 250：以 GPUI 为准，且不把差值当成越界。
        physics.reconcile((0.0, -250.0), (0.0, MAX), (600.0, VIEWPORT));
        assert_eq!(physics.vertical.position(), 250.0);
        assert_eq!(physics.vertical.excess(), 0.0);
        assert_eq!(physics.visual(), (0.0, 0.0));
        assert_eq!(physics.inertia, (0.0, 0.0));
    }

    #[test]
    fn wheel_inertia_stops_at_the_edge_and_hands_over_to_the_bounce() {
        let mut physics = ScrollPhysics::new(UiMotion::normal());
        let mut now = Instant::now();
        let mut response = ScrollPhysicsResponse::default();
        // 单个事件在采样窗口兜底下估不出速度，连续刻度才构成一次「甩动」。
        for _ in 0..3 {
            response = physics.observe(
                now,
                (0.0, 40.0),
                (0.0, MAX),
                (600.0, VIEWPORT),
                TouchPhase::Moved,
                false,
            );
            now += Duration::from_millis(16);
        }
        assert!(response.needs_frame, "a wheel flick must keep animating");

        let mut frame = now;
        let mut saw_bounce = false;
        for _ in 0..400 {
            frame += Duration::from_millis(16);
            let step = physics.step(frame, false);
            saw_bounce |= physics.vertical.is_bouncing();
            if !step.keep_going {
                break;
            }
        }
        assert!(saw_bounce, "reaching the edge must start the rubber band");
        assert_eq!(physics.visual(), (0.0, 0.0), "the bounce must settle back");
    }

    #[test]
    fn reduced_and_off_profiles_disable_the_physics() {
        let mut reduced = UiMotion::from_profile(oxideterm_theme::UiMotionProfile::Reduced);
        reduced.spatial_enabled = false;
        let mut physics = ScrollPhysics::new(reduced);
        let response = physics.observe(
            Instant::now(),
            (0.0, 60.0),
            (0.0, MAX),
            (600.0, VIEWPORT),
            TouchPhase::Moved,
            true,
        );
        assert_eq!(response.visual, (0.0, 0.0));
        assert!(!response.needs_frame);

        let mut off = ScrollPhysics::new(UiMotion::from_profile(
            oxideterm_theme::UiMotionProfile::Off,
        ));
        let response = off.observe(
            Instant::now(),
            (0.0, 120.0),
            (0.0, MAX),
            (600.0, VIEWPORT),
            TouchPhase::Moved,
            false,
        );
        assert_eq!(response, ScrollPhysicsResponse::default());
        assert_eq!(off.step(Instant::now(), false), ScrollPhysicsStep::default());
    }
}
