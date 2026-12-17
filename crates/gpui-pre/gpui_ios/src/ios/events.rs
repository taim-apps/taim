// Ported from itsbalamurali/gpui-mobile src/ios/window.rs (`step_pinch_delta`) @ gpui-mobile 0.1.0.
// Copyright Balamurali Pandranki. GPL-3.0-or-later OR AGPL-3.0-or-later OR Apache-2.0, see
// https://github.com/itsbalamurali/gpui-mobile.
//! Conversion from UIKit events to GPUI input events.

use gpui::{
    BackGestureEvent, BackGesturePhase, Modifiers, PinchEvent, Pixels, Point, ScrollDelta,
    ScrollEvent, ScrollSource, TouchId, TouchPhase, px,
};
use objc2_core_foundation::CGPoint;
use objc2_ui_kit::{
    UIGestureRecognizerState, UIKeyModifierFlags, UIPanGestureRecognizer, UIPinchGestureRecognizer,
    UIRectEdge, UIScreenEdgePanGestureRecognizer, UITouch, UITouchPhase, UIView,
};
use std::cell::Cell;

/// A release faster than this, in points per second toward going back, commits
/// a back gesture regardless of how far it travelled.
const BACK_COMMIT_VELOCITY: f64 = 300.;

/// Converts a step of the screen-edge back gesture, whose `Started` phase was
/// already delivered when the recognizer asked to begin.
///
/// Like `UINavigationController`, a release commits when the gesture is past
/// halfway without flicking back, or when it flicks forward quickly. Returns
/// `None` for states that carry no step.
pub fn back_event(
    recognizer: &UIScreenEdgePanGestureRecognizer,
    view: &UIView,
    start_position: Point<Pixels>,
) -> Option<BackGestureEvent> {
    // Gestures from the right edge move content leftward toward going back.
    let direction = if recognizer.edges() == UIRectEdge::Right {
        -1.
    } else {
        1.
    };
    let width = view.bounds().size.width.max(1.);
    let travel = recognizer.translationInView(Some(view)).x * direction;
    let progress = (travel / width).clamp(0., 1.);
    let phase = match recognizer.state() {
        UIGestureRecognizerState::Began | UIGestureRecognizerState::Changed => {
            BackGesturePhase::Progressed
        }
        UIGestureRecognizerState::Ended => {
            let velocity = recognizer.velocityInView(Some(view)).x * direction;
            if velocity > BACK_COMMIT_VELOCITY
                || (progress > 0.5 && velocity > -BACK_COMMIT_VELOCITY)
            {
                BackGesturePhase::Committed
            } else {
                BackGesturePhase::Cancelled
            }
        }
        UIGestureRecognizerState::Cancelled | UIGestureRecognizerState::Failed => {
            BackGesturePhase::Cancelled
        }
        _ => return None,
    };
    Some(BackGestureEvent {
        phase,
        start_position,
        progress: progress as f32,
    })
}

pub fn touch_location_in_view(touch: &UITouch, view: &UIView) -> Point<Pixels> {
    let location = touch.locationInView(Some(view));
    Point::new(px(location.x as f32), px(location.y as f32))
}

pub fn touch_phase(touch: &UITouch) -> TouchPhase {
    match touch.phase() {
        UITouchPhase::Began => TouchPhase::Started,
        UITouchPhase::Moved | UITouchPhase::Stationary => TouchPhase::Moved,
        UITouchPhase::Ended => TouchPhase::Ended,
        _ => TouchPhase::Cancelled,
    }
}

pub fn touch_id(touch: &UITouch) -> TouchId {
    TouchId(touch as *const UITouch as usize as u64)
}

/// Converts one step of a trackpad or mouse-wheel scroll gesture.
///
/// The recognizer's translation is reset after each step, so every event carries
/// only the movement since the previous one. UIKit reports the translation in
/// the direction the content should move, which matches GPUI's pixel deltas.
/// Returns `None` for states that carry no scroll.
pub fn scroll_event(recognizer: &UIPanGestureRecognizer, view: &UIView) -> Option<ScrollEvent> {
    let touch_phase = match recognizer.state() {
        UIGestureRecognizerState::Began => TouchPhase::Started,
        UIGestureRecognizerState::Changed => TouchPhase::Moved,
        UIGestureRecognizerState::Ended => TouchPhase::Ended,
        UIGestureRecognizerState::Cancelled | UIGestureRecognizerState::Failed => {
            TouchPhase::Cancelled
        }
        _ => return None,
    };
    let translation = recognizer.translationInView(Some(view));
    recognizer.setTranslation_inView(CGPoint::ZERO, Some(view));
    let location = recognizer.locationInView(Some(view));
    Some(ScrollEvent {
        position: Point::new(px(location.x as f32), px(location.y as f32)),
        delta: ScrollDelta::Pixels(Point::new(
            px(translation.x as f32),
            px(translation.y as f32),
        )),
        modifiers: modifiers(recognizer.modifierFlags()),
        touch_phase,
        source: ScrollSource::Pointer,
    })
}

/// Converts one step of a two-finger pinch into GPUI's incremental delta.
///
/// UIKit's `scale` is cumulative from the gesture's start, while GPUI's
/// [`PinchEvent::delta`] is the change since the previous event (positive when
/// zooming in). `scale` therefore holds the recognizer's current scale on entry
/// and is reset to `1.0` on every read, so a caller writing it back keeps each
/// event independent of the ones before it. Returns `None` when the scale is
/// unusable (non-finite or not positive), which UIKit can briefly report while
/// the fingers settle.
pub fn step_pinch_delta(phase: TouchPhase, scale: &Cell<f64>) -> Option<f32> {
    let scale = scale.replace(1.0);
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    match phase {
        // 手势刚开始（以及结束时）没有位移；结束态也返回 0，让消费者只做收尾。
        TouchPhase::Started | TouchPhase::Ended | TouchPhase::Cancelled => Some(0.0),
        TouchPhase::Moved => Some((scale - 1.0) as f32),
    }
}

/// Converts one step of a two-finger pinch gesture.
///
/// Returns `None` for states that carry no pinch.
pub fn pinch_event(recognizer: &UIPinchGestureRecognizer, view: &UIView) -> Option<PinchEvent> {
    let phase = match recognizer.state() {
        UIGestureRecognizerState::Began => TouchPhase::Started,
        UIGestureRecognizerState::Changed => TouchPhase::Moved,
        UIGestureRecognizerState::Ended => TouchPhase::Ended,
        UIGestureRecognizerState::Cancelled | UIGestureRecognizerState::Failed => {
            TouchPhase::Cancelled
        }
        _ => return None,
    };
    // 识别器的 scale 是累计值：先读进 Cell 交给换算函数，再把它重置后的 1.0 写回识别器。
    let scale = Cell::new(recognizer.scale());
    let delta = step_pinch_delta(phase, &scale);
    recognizer.setScale(scale.get());
    let location = recognizer.locationInView(Some(view));
    Some(PinchEvent {
        position: Point::new(px(location.x as f32), px(location.y as f32)),
        delta: delta?,
        modifiers: modifiers(recognizer.modifierFlags()),
        phase,
    })
}

fn modifiers(flags: UIKeyModifierFlags) -> Modifiers {
    Modifiers {
        control: flags.contains(UIKeyModifierFlags::Control),
        alt: flags.contains(UIKeyModifierFlags::Alternate),
        shift: flags.contains(UIKeyModifierFlags::Shift),
        platform: flags.contains(UIKeyModifierFlags::Command),
        function: false,
    }
}

pub fn touch_force(touch: &UITouch) -> Option<f32> {
    let maximum_force = touch.maximumPossibleForce();
    if maximum_force <= 0.0 {
        return None;
    }
    Some((touch.force() / maximum_force).clamp(0.0, 1.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::step_pinch_delta;
    use gpui::TouchPhase;
    use std::cell::Cell;

    #[test]
    fn step_pinch_delta_reports_growth_as_positive() {
        let scale = Cell::new(1.5);
        assert_eq!(step_pinch_delta(TouchPhase::Moved, &scale), Some(0.5));
    }

    #[test]
    fn step_pinch_delta_reports_shrink_as_negative() {
        let scale = Cell::new(0.8);
        let delta = step_pinch_delta(TouchPhase::Moved, &scale).unwrap();
        assert!((delta - -0.2).abs() < 1e-6, "delta was {delta}");
    }

    #[test]
    fn step_pinch_delta_resets_the_scale_it_read() {
        let scale = Cell::new(1.5);
        step_pinch_delta(TouchPhase::Moved, &scale);
        assert_eq!(scale.get(), 1.0);
    }

    #[test]
    fn step_pinch_delta_keeps_consecutive_events_independent() {
        // 识别器每次都被写回 1.0，所以第二次读到的 scale 只相对上一次读取，
        // 增量不会把第一次的缩放重复计入。
        let scale = Cell::new(2.0);
        assert_eq!(step_pinch_delta(TouchPhase::Moved, &scale), Some(1.0));
        scale.set(1.25);
        assert_eq!(step_pinch_delta(TouchPhase::Moved, &scale), Some(0.25));
    }

    #[test]
    fn step_pinch_delta_rejects_unusable_scale() {
        for unusable in [0.0, -1.0, f64::NAN] {
            let scale = Cell::new(unusable);
            assert_eq!(step_pinch_delta(TouchPhase::Moved, &scale), None);
        }
    }
}
