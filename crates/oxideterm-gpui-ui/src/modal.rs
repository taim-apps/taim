use crate::icons::LucideIcon;
use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba,
    Styled, Window, div, prelude::FluentBuilder, px, rgb, rgba, svg,
};
use oxideterm_theme::ThemeTokens;
use std::{
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

const TW_BLACK: u32 = 0x000000;
const DIALOG_BACKDROP_ALPHA: u32 = 0x59; // Softened modal scrim (~35% black) so underlying workspace stays legible.
const COMMAND_PALETTE_BACKDROP_ALPHA: u32 = 0x66; // Tauri CommandPalette overlayClassName bg-black/40.
const QUICKLOOK_BACKDROP_ALPHA: u32 = 0xcc; // Tauri QuickLook bg-black/80.
const TRANSPARENT_BACKDROP_ALPHA: u32 = 0x00; // Radix popover outside-hit-test layer.
const GPUI_BORDER_1_WIDTH: f32 = 1.0; // GPUI border_1() occupies one logical pixel inside rounded shells.
const GPUI_EDGE_CHILD_OVERDRAW_PX: f32 = 1.0; // Covers GPUI's rectangular overflow mask edge.
const IOS_SHEET_RADIUS: f32 = 22.0;
const IOS_SHEET_CLOSE_TARGET: f32 = 44.0;
const IOS_SHEET_CLOSE_BUTTON: f32 = 34.0;
const IOS_SHEET_CLOSE_ICON: f32 = 18.0;
static TAURI_BACKDROP_BLUR_ALLOWED: AtomicBool = AtomicBool::new(true);

// Tauri/Radix portals use z-50 for dialog/select/popover surfaces; GPUI uses
// deferred priority instead of CSS stacking, so keep the source z-index value
// named and centralized for every migrated floating layer.
pub const MODAL_KEY_CONTEXT: &str = "Modal";
pub const TAURI_POPOVER_LAYER_PRIORITY: usize = 50;
pub const TAURI_SELECT_LAYER_PRIORITY: usize = 50;
// Tauri TooltipContent uses z-[9999], intentionally above normal portals.
pub const TAURI_TOOLTIP_LAYER_PRIORITY: usize = 9_999;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TauriBackdropRole {
    Dialog,
    CommandPalette,
    QuickLook,
    Popover,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OverlayDismissPolicy {
    ProtectedDialog,
    DismissibleDialog,
    ProtectedCommandPalette,
    DismissibleCommandPalette,
    DismissibleQuickLook,
    DismissiblePopover,
}

impl OverlayDismissPolicy {
    pub fn backdrop_role(self) -> TauriBackdropRole {
        match self {
            Self::ProtectedDialog | Self::DismissibleDialog => TauriBackdropRole::Dialog,
            Self::ProtectedCommandPalette | Self::DismissibleCommandPalette => {
                TauriBackdropRole::CommandPalette
            }
            Self::DismissibleQuickLook => TauriBackdropRole::QuickLook,
            Self::DismissiblePopover => TauriBackdropRole::Popover,
        }
    }

    pub fn dismisses_on_outside_pointer(self) -> bool {
        // Protected auth/editor states still need the modal event island, but
        // outside pointer-down must not silently cancel them unless the Tauri
        // source proves that behavior for that exact dialog.
        !matches!(self, Self::ProtectedDialog | Self::ProtectedCommandPalette)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TauriBackdropEffect {
    pub color: Rgba,
    pub blur_px: Option<f32>,
}

pub fn set_tauri_backdrop_blur_allowed(allowed: bool) {
    // Native render-profile changes are global app appearance state, the same
    // way Tauri writes data-frosted/data-animation attributes on the root.
    TAURI_BACKDROP_BLUR_ALLOWED.store(allowed, Ordering::Relaxed);
}

pub(crate) fn backdrop_blur_allowed() -> bool {
    TAURI_BACKDROP_BLUR_ALLOWED.load(Ordering::Relaxed)
}

pub fn backdrop_source_effect(role: TauriBackdropRole) -> TauriBackdropEffect {
    // 模态遮罩只压暗背景，不做背景模糊：模糊会让底层内容糊成一团灰，
    // 对话框本身改为不透明表面（见 surface::material_surface 的 Dialog 分支）。
    TauriBackdropEffect {
        color: backdrop_color(role),
        blur_px: None,
    }
}

pub fn backdrop_effect_with_blur_allowed(
    role: TauriBackdropRole,
    blur_allowed: bool,
) -> TauriBackdropEffect {
    let mut effect = backdrop_source_effect(role);
    if !blur_allowed {
        // Tauri disables these backdrop-blur classes on unsafe Linux webview
        // profiles. Native uses render-policy's blur allowance as the same
        // compatibility gate for GPUI top-layer effects.
        effect.blur_px = None;
    }
    effect
}

pub fn backdrop_effect(role: TauriBackdropRole) -> TauriBackdropEffect {
    backdrop_effect_with_blur_allowed(role, backdrop_blur_allowed())
}

pub fn backdrop_color(role: TauriBackdropRole) -> Rgba {
    let alpha = match role {
        TauriBackdropRole::Dialog => DIALOG_BACKDROP_ALPHA,
        TauriBackdropRole::CommandPalette => COMMAND_PALETTE_BACKDROP_ALPHA,
        TauriBackdropRole::QuickLook => QUICKLOOK_BACKDROP_ALPHA,
        TauriBackdropRole::Popover => TRANSPARENT_BACKDROP_ALPHA,
    };
    rgba((TW_BLACK << 8) | alpha)
}

pub fn dialog_backdrop_color() -> Rgba {
    backdrop_color(TauriBackdropRole::Dialog)
}

pub fn quicklook_backdrop_color() -> Rgba {
    backdrop_color(TauriBackdropRole::QuickLook)
}

/// 无背景关闭动作的模态遮罩；有遮罩点击关闭需求的调用方使用 `dismissible_modal_overlay`。
pub fn modal_overlay(tokens: &ThemeTokens, dialog: impl IntoElement) -> AnyElement {
    dialog_overlay(tokens, dialog)
}

pub fn modal_backdrop(backdrop: Rgba) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(backdrop)
        .occlude()
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_scroll(|_, _, cx| cx.stop_propagation())
}

pub fn dialog_backdrop() -> Div {
    // Radix DialogOverlay is modal: pointer and wheel events cannot fall through
    // to the background surface while the dialog is open.
    modal_backdrop_for_policy(OverlayDismissPolicy::ProtectedDialog)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

fn modal_backdrop_for_policy(policy: OverlayDismissPolicy) -> Div {
    let effect = backdrop_effect(policy.backdrop_role());
    // Tauri paints these top-layer overlays with CSS backdrop-filter, which
    // samples the already-rendered app behind the element. GPUI now receives an
    // order-aware backdrop primitive here; backends without framebuffer sampling
    // still fallback to the source overlay color.
    match effect.blur_px {
        Some(blur_px) => modal_backdrop_with_effect(effect.color, blur_px),
        None => modal_backdrop(effect.color),
    }
}

pub fn staged_overlay_root() -> Div {
    modal_backdrop(rgba(TW_BLACK << 8 | TRANSPARENT_BACKDROP_ALPHA))
}

pub fn staged_overlay_scrim(
    tokens: &ThemeTokens,
    id: impl Into<gpui::ElementId>,
    role: TauriBackdropRole,
    visible: bool,
) -> AnyElement {
    let effect = backdrop_effect(role);
    let mut scrim = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .bg(effect.color);
    if let Some(blur_px) = effect.blur_px {
        scrim = scrim.backdrop_blur(px(blur_px));
    }
    crate::motion::fade(
        tokens,
        id,
        scrim,
        crate::motion::MotionDuration::Micro,
        visible,
    )
}

fn modal_backdrop_with_effect(backdrop: Rgba, blur_px: f32) -> Div {
    modal_backdrop(backdrop).backdrop_blur(px(blur_px))
}

fn dismissible_modal_backdrop(policy: OverlayDismissPolicy) -> Div {
    // Tauri shadcn/Radix Dialog keeps the overlay modal, but pointer-down on
    // the overlay itself drives onOpenChange(false). Callers attach their close
    // callback here and stop propagation on the dialog content.
    debug_assert!(policy.dismisses_on_outside_pointer());
    modal_backdrop_for_policy(policy)
}

pub fn dismissible_dialog_backdrop() -> Div {
    dismissible_modal_backdrop(OverlayDismissPolicy::DismissibleDialog)
}

pub fn command_palette_backdrop() -> Div {
    // Tauri CommandPalette overrides DialogOverlay with overlayClassName
    // "bg-black/40"; keep that as a named top-layer role instead of letting
    // feature code hand-pick a translucent black.
    modal_backdrop_for_policy(OverlayDismissPolicy::ProtectedCommandPalette)
}

pub fn dismissible_command_palette_backdrop() -> Div {
    // Same outside-dismiss contract as Radix Dialog, but with CommandPalette's
    // lighter overlayClassName rather than the default DialogOverlay color.
    dismissible_modal_backdrop(OverlayDismissPolicy::DismissibleCommandPalette)
}

pub fn quicklook_backdrop() -> Div {
    // Tauri QuickLook uses bg-black/80 with the same backdrop-blur-sm class as
    // DialogOverlay; left-clicking the backdrop itself closes the preview.
    dismissible_modal_backdrop(OverlayDismissPolicy::DismissibleQuickLook)
}

pub fn popover_backdrop() -> Div {
    // Radix popovers/context menus dismiss on outside pointer activity while
    // their portal content remains interactive.
    let role = OverlayDismissPolicy::DismissiblePopover.backdrop_role();
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .bg(backdrop_color(role))
        .occlude()
        .on_scroll(|_, _, cx| cx.stop_propagation())
}

pub fn overlay_content_boundary<E>(content: E) -> E
where
    E: InteractiveElement,
{
    // Browser/Radix overlay content is an event island: pointer and wheel input
    // inside the panel must not bubble to the outside-dismiss layer or scroll
    // the terminal/page behind it.
    content
        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Right, |_event, _window, cx| {
            cx.stop_propagation();
        })
        .on_scroll(|_, _, cx| cx.stop_propagation())
}

pub fn staged_dialog_overlay(
    tokens: &ThemeTokens,
    id: impl Into<gpui::ElementId>,
    role: TauriBackdropRole,
    root: Div,
    card: Div,
    offset_y: f32,
    tier: crate::motion::MotionDuration,
    visible: bool,
) -> AnyElement {
    let id = id.into();
    root.child(staged_overlay_scrim(
        tokens,
        (id.clone(), "scrim"),
        role,
        visible,
    ))
    .child(crate::motion::zoom_fade_y(
        tokens,
        (id, "card"),
        card,
        offset_y,
        0.95,
        gpui::point(0.5, 0.5),
        tier,
        visible,
    ))
    .into_any_element()
}

pub fn dialog_overlay(tokens: &ThemeTokens, dialog: impl IntoElement) -> AnyElement {
    staged_dialog_overlay(
        tokens,
        "dialog-content",
        TauriBackdropRole::Dialog,
        staged_overlay_root().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
        div().child(dialog),
        8.0,
        crate::motion::MotionDuration::Control,
        true,
    )
}

pub fn modal_container(tokens: &ThemeTokens) -> Div {
    dialog_content(tokens)
}

pub fn rounded_shell_child_radius(radius: f32) -> f32 {
    // Browser border-radius clips child backgrounds through the border box.
    // GPUI 0.2.2 only applies a rectangular overflow mask, so edge children
    // need a one-pixel inner overdraw to avoid parent-color seams at corners.
    (radius - GPUI_BORDER_1_WIDTH - GPUI_EDGE_CHILD_OVERDRAW_PX).max(0.0)
}

pub fn dialog_content(tokens: &ThemeTokens) -> Div {
    let theme = tokens.ui;
    let content =
        crate::surface::material_surface(tokens, div(), crate::surface::MaterialRole::Dialog)
            .w(px(tokens.metrics.modal_width))
            .rounded(px(tokens.radii.lg))
            .overflow_hidden()
            .border_1()
            .border_color(rgba((theme.border << 8) | 0xb3))
            .child(crate::surface::panel_edge_highlight(
                tokens,
                if backdrop_blur_allowed() {
                    tokens.metrics.panel_vibrancy_alpha
                } else {
                    1.0
                },
                tokens.radii.lg,
            ));
    crate::surface::theme_overlay_surface_shadow(content, tokens)
}

pub fn modal_header(tokens: &ThemeTokens, title: String, subtitle: String) -> AnyElement {
    dialog_header(tokens)
        .child(dialog_title(tokens, title))
        .child(dialog_description(tokens, subtitle))
        .into_any_element()
}

pub fn dialog_header(tokens: &ThemeTokens) -> Div {
    let theme = tokens.ui;
    div()
        .flex()
        .flex_col()
        .flex_none()
        .justify_center()
        .px(px(tokens.metrics.modal_header_padding_x))
        .py(px(tokens.metrics.modal_header_padding_y))
        // Tauri DialogContent uses rounded + overflow-hidden; GPUI edge
        // children need matching corners so painted header backgrounds cannot
        // show rectangular pixels outside the shell radius.
        .rounded_t(px(rounded_shell_child_radius(tokens.radii.lg)))
        .bg(rgba((theme.bg_panel << 8) | 0x26))
        .border_b_1()
        .border_color(rgba((theme.border << 8) | 0x80))
}

pub fn dialog_title(tokens: &ThemeTokens, title: String) -> Div {
    div()
        .text_size(px(tokens.metrics.ui_text_sm))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .line_height(px(tokens.metrics.ui_text_sm))
        .text_color(rgb(tokens.ui.text_heading))
        .child(title)
}

pub fn dialog_description(tokens: &ThemeTokens, description: String) -> Div {
    div()
        .mt(px(tokens.spacing.one + tokens.spacing.one / 2.0))
        .text_size(px(tokens.metrics.ui_text_sm))
        .text_color(rgb(tokens.ui.text_muted))
        .child(description)
}

pub fn modal_body(tokens: &ThemeTokens) -> Div {
    div()
        .p(px(tokens.metrics.modal_body_padding))
        .flex()
        .flex_col()
        .gap(px(tokens.metrics.modal_body_gap))
}

pub fn modal_footer(tokens: &ThemeTokens) -> Div {
    dialog_footer(tokens)
}

pub fn dialog_footer(tokens: &ThemeTokens) -> Div {
    let theme = tokens.ui;
    div()
        .h(px(tokens.metrics.modal_footer_height))
        .px(px(tokens.metrics.modal_footer_padding_x))
        .flex()
        .flex_row()
        .items_center()
        .justify_end()
        .gap_2()
        .border_t_1()
        .border_color(rgba((theme.border << 8) | 0x80))
        // Mirrors browser clipping for the footer background at the bottom
        // edge of shared DialogContent surfaces.
        .rounded_b(px(rounded_shell_child_radius(tokens.radii.lg)))
        .bg(rgba((theme.bg_panel << 8) | 0x26))
}

/// 贴底铺满宽度的 iOS sheet 外壳：顶部圆角、明确的关闭按钮、安全区避让与事件隔离，
/// 内部字段、按钮与交互完全沿用调用方原有内容。
fn ios_sheet_container(
    tokens: &ThemeTokens,
    window: &Window,
    dismiss: Rc<dyn Fn(&gpui::MouseDownEvent, &mut Window, &mut App)>,
) -> Div {
    let insets = window.insets().effective();
    let theme = tokens.ui;
    // 顶部关闭按钮直接复用遮罩的关闭回调；内部字段树与表单动作完全不动。
    let close = div()
        .id("ios-sheet-close")
        .flex_none()
        .w(px(IOS_SHEET_CLOSE_TARGET))
        .h(px(IOS_SHEET_CLOSE_TARGET))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            dismiss(event, window, cx);
            cx.stop_propagation();
        })
        .child(
            div()
                .w(px(IOS_SHEET_CLOSE_BUTTON))
                .h(px(IOS_SHEET_CLOSE_BUTTON))
                .rounded_full()
                .border_1()
                .border_color(rgba((theme.border << 8) | 0x80))
                .bg(rgb(theme.bg_elevated))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(LucideIcon::X.path())
                        .size(px(IOS_SHEET_CLOSE_ICON))
                        .text_color(rgb(theme.text)),
                ),
        );
    // 底部安全区留在 sheet 自身背景内，避免 Home Indicator 区域露出遮罩形成断层。
    let content = div()
        .w_full()
        .h_full()
        .flex()
        .flex_col()
        .rounded_t(px(IOS_SHEET_RADIUS))
        .overflow_hidden()
        .border_1()
        .border_color(rgba((theme.border << 8) | 0x80))
        .bg(rgb(theme.bg_panel))
        .pb(px(f32::from(insets.bottom)))
        .child(div().flex_none().px(px(12.0)).child(close));
    overlay_content_boundary(
        crate::surface::theme_overlay_surface_shadow(content, tokens)
            .max_h(px(
                f32::from(window.viewport_size().height) - f32::from(insets.top),
            )),
    )
}

/// 统一模态遮罩：iOS 下组装标准 sheet 外壳与上滑淡入，其它平台保持桌面弹窗的居中缩放；
/// 背景点击回调与退出期事件屏蔽由遮罩统一持有，调用方只负责内容树。
pub fn dismissible_modal_overlay(
    tokens: &ThemeTokens,
    window: &Window,
    id: impl Into<gpui::ElementId>,
    on_background_mouse_down: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static,
    content: Div,
    visible: bool,
) -> AnyElement {
    let id = id.into();
    let scrim_id = (id.clone(), "scrim");
    let card_id = (id, "content");
    let dismiss: Rc<dyn Fn(&gpui::MouseDownEvent, &mut Window, &mut App)> =
        Rc::new(on_background_mouse_down);
    // sheet 贴底对齐；桌面弹窗仍需遮罩的 items_center 居中。
    let backdrop = if crate::is_ios_compact_sheet() {
        staged_overlay_root().items_end()
    } else {
        staged_overlay_root()
    };
    let backdrop = backdrop
        .on_mouse_down(MouseButton::Left, {
            let dismiss = dismiss.clone();
            move |event, window, cx| dismiss(event, window, cx)
        })
        .child(staged_overlay_scrim(
            tokens,
            scrim_id,
            TauriBackdropRole::Dialog,
            visible,
        ))
        .when(!visible, |root| {
            // 退出期仍挂载表单用于绘制，顶层屏蔽避免延迟清理期间误触。
            root.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                    })
                    .on_scroll(|_event, _window, cx| cx.stop_propagation()),
            )
        });
    let card = if crate::is_ios_compact_sheet() {
        // sheet 自身即顶层连续表面，抹平调用方桌面卡片的阴影、边框与圆角；
        // 只改最外层容器，内部子卡片与字段样式不受影响。
        let flat_content = content
            .shadow_none()
            .border_0()
            .rounded_none()
            .w_full()
            .flex_1()
            .min_h(px(0.0))
            .bg(rgb(tokens.ui.bg_panel));
        // deck 从状态栏下方一直贴到屏幕底边，与 Termius 等原生大 detent sheet 一致；
        // 顶部让位与 ios_sheet_container 的 max_h 同源，内容超长时由表单内部滚动承载。
        let top_inset = f32::from(window.insets().effective().top);
        let deck = div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(f32::from(window.viewport_size().height) - top_inset))
            .flex()
            .flex_col()
            .child(ios_sheet_container(tokens, window, dismiss).child(flat_content));
        crate::motion::sheet_slide_fade_y(
            tokens,
            card_id,
            deck,
            crate::motion::MotionDuration::Overlay,
            visible,
        )
    } else {
        crate::motion::zoom_fade_y(
            tokens,
            card_id,
            content,
            8.0,
            0.955,
            gpui::point(0.5, 0.5),
            crate::motion::MotionDuration::Control,
            visible,
        )
    };
    backdrop.child(card).into_any_element()
}
