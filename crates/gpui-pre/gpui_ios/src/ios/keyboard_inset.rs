// Ported from flutter/flutter engine/src/flutter/shell/platform/darwin/ios/framework/Source/KeyboardInsetManager.swift
// and the keyboard test cases of FlutterViewControllerTest.mm @ 3.50.1 (ae9b586f34a8443573f82ef57c3bf914a908cbf7).
// Copyright 2014 The Flutter Authors. BSD-3-Clause, see third_party/flutter/LICENSE.
//! 键盘底部 inset 的纯值计算：只决定目标 inset，不持有动画状态。
//!
//! inset 与动画参数都来自 UIKit 键盘通知，窗口侧用系统动画参数同步到 `Window.insets().ime`，
//! 不在这里逐帧采样、也不复制通知的曲线。

/// A `CGRect` as plain values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub(crate) const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    fn max_y(&self) -> f64 {
        self.y + self.height
    }

    /// `CGRect.isEmpty`: no width or no height.
    fn is_empty(&self) -> bool {
        self.width <= 0. || self.height <= 0.
    }

    /// `CGRect.intersection`, with no size where they don't meet (UIKit's null rect has none).
    fn intersection(&self, other: &Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let width = (self.x + self.width).min(other.x + other.width) - x;
        let height = self.max_y().min(other.max_y()) - y;
        if width < 0. || height < 0. {
            return Rect::default();
        }
        Rect::new(x, y, width, height)
    }
}

/// Which keyboard notification UIKit sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotificationName {
    WillShow,
    WillChangeFrame,
    WillHide,
}

/// A keyboard notification's `userInfo`, in the screen's coordinate space as UIKit gives it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyboardNotification {
    pub name: NotificationName,
    /// `UIKeyboardFrameEndUserInfoKey` (zero when absent).
    pub end: Rect,
    /// `UIKeyboardAnimationDurationUserInfoKey`, seconds (0 when absent).
    pub duration: f64,
    /// `UIKeyboardAnimationCurveUserInfoKey` translated to a `UIViewAnimationOptions` curve.
    pub curve: i64,
    /// `UIKeyboardIsLocalUserInfoKey`: false for another app's keyboard (iPad Split View); absent counts as local.
    pub is_local: Option<bool>,
}

/// Where the view is in its screen's coordinate space.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewGeometry {
    /// The screen's bounds.
    pub screen: Rect,
    /// The view's bounds in the screen's coordinate space (`convertViewRectToScreen:`).
    pub view_in_screen: Rect,
    /// `isPadInSlideOverOrStageManagerMode`: an iPad view of compact width and regular height.
    pub pad_in_slide_over_or_stage_manager: bool,
}

/// Flutter's `FlutterKeyboardMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyboardMode {
    Hidden,
    Docked,
    Floating,
}

/// What the window does for a notification. 动画本身由 UIKit 执行，这里只给出目标与系统参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum KeyboardInsetAction {
    /// Another app's keyboard, or a dragged one: nothing.
    Ignore,
    /// The inset is already the target: nothing.
    Unchanged,
    /// Cancel any animation and set the inset to 0 now.
    HideImmediately,
    /// 由 UIKit 按通知的 duration 与 curve 把 inset 同步到目标值。
    Apply {
        inset: f64,
        duration: f64,
        curve: i64,
    },
}

/// inset 目标状态；动画的逐帧进度不在这里持有。
#[derive(Debug, Default)]
pub(crate) struct KeyboardInsetManager {
    pub target_view_inset_bottom: f64,
}

impl KeyboardInsetManager {
    pub(crate) fn handle_keyboard_notification(
        &mut self,
        notification: &KeyboardNotification,
        geometry: &ViewGeometry,
    ) -> KeyboardInsetAction {
        if should_ignore_keyboard_notification(notification) {
            return KeyboardInsetAction::Ignore;
        }
        let keyboard_mode = calculate_keyboard_attach_mode(notification, geometry);
        let calculated_inset = calculate_keyboard_inset(&notification.end, keyboard_mode, geometry);

        // 密码管理器提示抢占时 UIKit 会紧接着发 WillHide 且 inset 为 0、duration 为 0；
        // 这种通知没有可同步的动画，直接清零避免残留遮挡。
        if keyboard_mode == KeyboardMode::Hidden
            && calculated_inset == 0.
            && notification.duration == 0.
        {
            self.target_view_inset_bottom = 0.;
            return KeyboardInsetAction::HideImmediately;
        }

        if self.target_view_inset_bottom == calculated_inset {
            return KeyboardInsetAction::Unchanged;
        }
        self.target_view_inset_bottom = calculated_inset;
        KeyboardInsetAction::Apply {
            inset: calculated_inset,
            duration: notification.duration,
            curve: notification.curve,
        }
    }
}

/// Flutter's `shouldIgnoreKeyboardNotification(_:)`. Its other-view-controller check is not needed: each GPUI window
/// observes for its own view.
pub(crate) fn should_ignore_keyboard_notification(notification: &KeyboardNotification) -> bool {
    if notification.name == NotificationName::WillHide {
        return false;
    }
    if notification.name == NotificationName::WillChangeFrame && notification.end == Rect::default()
    {
        return true;
    }
    if notification.end.is_empty() {
        return false;
    }
    // Keyboard notifications related to other apps (e.g. in split view mode on iPad).
    notification.is_local == Some(false)
}

/// Flutter's `calculateKeyboardAttachMode(_:)`.
///
/// Docked mode includes docked, split docked, expanded shortcuts bar (when opening via click), and minimized
/// shortcuts bar (when opened via click). Floating includes undocked, split, floating, expanded shortcuts bar (when
/// dragged and dropped), and minimized shortcuts bar (when dragged and dropped).
pub(crate) fn calculate_keyboard_attach_mode(
    notification: &KeyboardNotification,
    geometry: &ViewGeometry,
) -> KeyboardMode {
    if notification.name == NotificationName::WillHide {
        return KeyboardMode::Hidden;
    }
    let keyboard_frame = notification.end;
    if keyboard_frame == Rect::default() {
        return KeyboardMode::Floating;
    }
    if keyboard_frame.is_empty() {
        return KeyboardMode::Hidden;
    }
    let screen_rect = geometry.screen;
    let mut adjusted_keyboard_frame = keyboard_frame;
    adjusted_keyboard_frame.y +=
        calculate_multitasking_adjustment(&screen_rect, &keyboard_frame, geometry);

    let intersection = adjusted_keyboard_frame.intersection(&screen_rect);
    if intersection.height.round() > 0. && intersection.width > 0. {
        if adjusted_keyboard_frame.max_y().round() < screen_rect.height {
            return KeyboardMode::Floating;
        }
        return KeyboardMode::Docked;
    }
    KeyboardMode::Hidden
}

/// Flutter's `calculateMultitaskingAdjustment(_:keyboardFrame:)`.
pub(crate) fn calculate_multitasking_adjustment(
    screen_rect: &Rect,
    keyboard_frame: &Rect,
    geometry: &ViewGeometry,
) -> f64 {
    if !geometry.pad_in_slide_over_or_stage_manager {
        return 0.;
    }
    if screen_rect.height == keyboard_frame.max_y() {
        return 0.;
    }
    let offset = screen_rect.height - geometry.view_in_screen.max_y();
    offset.max(0.)
}

/// Flutter's `calculateKeyboardInset(_:keyboardMode:)`, in points: the height of the docked keyboard's part that
/// covers the view. 浮动与拆分键盘不覆盖窗口底部时 inset 为 0，与现状一致。
pub(crate) fn calculate_keyboard_inset(
    keyboard_frame: &Rect,
    keyboard_mode: KeyboardMode,
    geometry: &ViewGeometry,
) -> f64 {
    if keyboard_mode != KeyboardMode::Docked {
        return 0.;
    }
    keyboard_frame.intersection(&geometry.view_in_screen).height
}

#[cfg(test)]
mod tests {
    use super::*;
    use NotificationName::*;

    // FlutterViewControllerTest's mock screen (iPhone 14 pixels, scale 1).
    const W: f64 = 1170.;
    const H: f64 = 2532.;
    const SCREEN: Rect = Rect::new(0., 0., W, H);
    const FULL: ViewGeometry = ViewGeometry {
        screen: SCREEN,
        view_in_screen: SCREEN,
        pad_in_slide_over_or_stage_manager: false,
    };

    fn notification(name: NotificationName, end: Rect, is_local: bool) -> KeyboardNotification {
        KeyboardNotification {
            name,
            end,
            duration: 0.25,
            curve: 0,
            is_local: Some(is_local),
        }
    }

    #[test]
    fn calculate_keyboard_attach_mode_rows() {
        let long_decimal_height = 320.666666666666666;
        let rows = [
            ("hide notification", WillHide, Rect::default(), KeyboardMode::Hidden),
            ("all zeros", WillChangeFrame, Rect::default(), KeyboardMode::Floating),
            ("0 height", WillChangeFrame, Rect::new(0., 0., W, 0.), KeyboardMode::Hidden),
            ("floating", WillChangeFrame, Rect::new(0., 0., 320., 320.), KeyboardMode::Floating),
            ("undocked", WillChangeFrame, Rect::new(0., 0., W, 320.), KeyboardMode::Floating),
            ("docked", WillChangeFrame, Rect::new(0., H - 320., W, 320.), KeyboardMode::Docked),
            (
                "docked - rounded values",
                WillChangeFrame,
                Rect::new(0., H - long_decimal_height, W, long_decimal_height),
                KeyboardMode::Docked,
            ),
            (
                "hidden - rounded values",
                WillChangeFrame,
                Rect::new(0., H - 0.0000001, W, long_decimal_height),
                KeyboardMode::Hidden,
            ),
            ("hidden", WillChangeFrame, Rect::new(0., H, W, 320.), KeyboardMode::Hidden),
        ];
        for (name, notification_name, end, mode) in rows {
            let got =
                calculate_keyboard_attach_mode(&notification(notification_name, end, true), &FULL);
            assert_eq!(got, mode, "{name}");
        }
    }

    #[test]
    fn should_ignore_keyboard_notification_rows() {
        let valid = Rect::new(0., H - 320., W, 320.);
        let rows = [
            ("Hide notification, valid keyboard", WillHide, valid, false, false),
            ("All zero keyboard", WillChangeFrame, Rect::default(), true, true),
            ("Zero height keyboard", WillChangeFrame, Rect::new(0., 0., W, 0.), false, false),
            (
                "Valid keyboard, triggered from another app",
                WillChangeFrame,
                valid,
                false,
                true,
            ),
            ("Valid keyboard", WillChangeFrame, valid, true, false),
        ];
        for (name, notification_name, end, is_local, ignored) in rows {
            let got = should_ignore_keyboard_notification(&notification(
                notification_name,
                end,
                is_local,
            ));
            assert_eq!(got, ignored, "{name}");
        }
    }

    #[test]
    fn multitasking_adjustment_and_inset() {
        let view = Rect::new(0., 0., 320., H - 20.);
        let keyboard = Rect::new(20., H - 320., W, 300.);
        let slide_over = ViewGeometry {
            screen: SCREEN,
            view_in_screen: view,
            pad_in_slide_over_or_stage_manager: true,
        };
        assert_eq!(
            calculate_multitasking_adjustment(&SCREEN, &keyboard, &slide_over),
            20.
        );
        let geometry = ViewGeometry {
            pad_in_slide_over_or_stage_manager: false,
            ..slide_over
        };
        assert_eq!(
            calculate_keyboard_inset(&keyboard, KeyboardMode::Docked, &geometry),
            300.
        );
        assert_eq!(
            calculate_keyboard_inset(&keyboard, KeyboardMode::Floating, &geometry),
            0.
        );
    }

    #[test]
    fn handle_keyboard_notification_rows() {
        // 每行：起始目标 inset、若干通知与期望动作、每步后的目标 inset。
        // 系统动画只同步目标值，同方向的连续帧变化直接给出新的 Apply 目标。
        type Step = (
            (NotificationName, Rect, Rect, f64),
            KeyboardInsetAction,
            f64,
        );
        let docked = Rect::new(0., H - 320., W, 320.);
        let apply = |inset| KeyboardInsetAction::Apply {
            inset,
            duration: 0.25,
            curve: 0,
        };
        let rows: &[(&str, f64, &[Step])] = &[
            (
                "testHandleKeyboardNotification",
                0.,
                &[( (WillShow, Rect::default(), docked, 0.25), apply(320.), 320.)],
            ),
            (
                "testEnsureBottomInsetIsZeroWhenKeyboardDismissed",
                10.,
                &[(
                    (WillHide, Rect::default(), Rect::default(), 0.25),
                    apply(0.),
                    0.,
                )],
            ),
            (
                "testStopKeyBoardAnimationWhenReceivedWillHideNotificationAfterWillShowNotification",
                0.,
                &[
                    ((WillShow, Rect::default(), docked, 0.25), apply(320.), 320.),
                    (
                        (WillHide, Rect::default(), docked, 0.),
                        KeyboardInsetAction::HideImmediately,
                        0.,
                    ),
                ],
            ),
            (
                "testKeyboardAnimationIsShowingAndCompounding",
                0.,
                &[
                    (
                        (
                            WillChangeFrame,
                            Rect::new(0., H, W, 250.),
                            Rect::new(0., H - 250., W, 500.),
                            0.25,
                        ),
                        apply(250.),
                        250.,
                    ),
                    (
                        (
                            WillChangeFrame,
                            Rect::new(0., H - 250., W, 250.),
                            Rect::new(0., H - 500., W, 500.),
                            0.25,
                        ),
                        apply(500.),
                        500.,
                    ),
                    (
                        (
                            WillChangeFrame,
                            Rect::new(0., H - 500., W, 250.),
                            Rect::new(0., H - 250., W, 500.),
                            0.25,
                        ),
                        apply(250.),
                        250.,
                    ),
                    (
                        (
                            WillChangeFrame,
                            Rect::new(0., H - 250., W, 250.),
                            Rect::new(0., H, W, 500.),
                            0.25,
                        ),
                        apply(0.),
                        0.,
                    ),
                ],
            ),
            (
                "GPUI: a repeated frame is unchanged; another app's keyboard is ignored",
                0.,
                &[
                    ((WillShow, Rect::default(), docked, 0.25), apply(320.), 320.),
                    (
                        (WillChangeFrame, docked, docked, 0.25),
                        KeyboardInsetAction::Unchanged,
                        320.,
                    ),
                ],
            ),
        ];
        for (name, initial, steps) in rows {
            let mut manager = KeyboardInsetManager {
                target_view_inset_bottom: *initial,
            };
            for (index, ((notification_name, _begin, end, duration), action, target)) in
                steps.iter().enumerate()
            {
                let notification = KeyboardNotification {
                    name: *notification_name,
                    end: *end,
                    duration: *duration,
                    curve: 0,
                    is_local: Some(true),
                };
                assert_eq!(
                    manager.handle_keyboard_notification(&notification, &FULL),
                    *action,
                    "{name}, step {index}"
                );
                assert_eq!(
                    manager.target_view_inset_bottom, *target,
                    "{name}, step {index}"
                );
            }
        }
        let mut other_app = KeyboardInsetManager::default();
        let notification = KeyboardNotification {
            is_local: Some(false),
            ..notification(WillChangeFrame, docked, false)
        };
        assert_eq!(
            other_app.handle_keyboard_notification(&notification, &FULL),
            KeyboardInsetAction::Ignore
        );
    }
}
