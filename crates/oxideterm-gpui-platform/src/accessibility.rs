//! 系统无障碍显示偏好的统一探测。
//!
//! 偏好只在窗口创建与激活时采样：macOS 没有向 GPUI 暴露偏好变更通知，
//! 轮询既浪费帧预算也无法及时响应，采样点集中在应用生命周期边界。

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AccessibilityPreferences {
    /// 「降低动态」：动效档位封顶为 `Reduced`，不关闭淡入淡出。
    pub reduce_motion: bool,
    /// 「减少透明度」：材质与毛玻璃退化为不透明实色。
    pub reduce_transparency: bool,
    /// 「提高对比度」：边框与禁用文字改用不透明加深，而非仅靠透明度。
    pub increase_contrast: bool,
}

pub fn preferences() -> AccessibilityPreferences {
    imp::preferences()
}

impl AccessibilityPreferences {
    /// 系统偏好只会把用户档位往更保守的方向收敛，不会替用户提速。
    pub fn clamp_motion_profile(
        self,
        profile: oxideterm_theme::UiMotionProfile,
    ) -> oxideterm_theme::UiMotionProfile {
        use oxideterm_theme::UiMotionProfile;
        // Off 保持关闭；Reduced 已经是最保守的开启档位。
        if self.reduce_motion && matches!(profile, UiMotionProfile::Normal | UiMotionProfile::Fast)
        {
            UiMotionProfile::Reduced
        } else {
            profile
        }
    }

    /// 减少透明度时，半透明材质必须换成可读的实底。
    pub fn surface_opaque(self, alpha: f32) -> f32 {
        if self.reduce_transparency {
            1.0
        } else {
            alpha
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2_app_kit::NSWorkspace;

    use super::AccessibilityPreferences;

    pub(super) fn preferences() -> AccessibilityPreferences {
        // AppKit 要求主线程访问 NSWorkspace；窗口生命周期回调都在主线程上，
        // 这里直接读取，与 gpui_macos 对 NSWorkspace 的既有访问方式一致。
        let workspace = NSWorkspace::sharedWorkspace();
        AccessibilityPreferences {
            reduce_motion: workspace.accessibilityDisplayShouldReduceMotion(),
            reduce_transparency: workspace.accessibilityDisplayShouldReduceTransparency(),
            increase_contrast: workspace.accessibilityDisplayShouldIncreaseContrast(),
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::AccessibilityPreferences;

    pub(super) fn preferences() -> AccessibilityPreferences {
        // Windows 与 Linux 的高对比度/动画偏好尚未接入 GPUI 平台层，
        // 返回默认值保持行为不变，等平台层提供 API 后再补齐。
        AccessibilityPreferences::default()
    }
}

#[cfg(test)]
mod tests {
    use oxideterm_theme::UiMotionProfile;

    use super::AccessibilityPreferences;

    fn prefs(reduce_motion: bool, reduce_transparency: bool) -> AccessibilityPreferences {
        AccessibilityPreferences {
            reduce_motion,
            reduce_transparency,
            increase_contrast: false,
        }
    }

    #[test]
    fn reduce_motion_caps_only_faster_profiles() {
        let reduced = prefs(true, false);
        assert_eq!(
            reduced.clamp_motion_profile(UiMotionProfile::Fast),
            UiMotionProfile::Reduced
        );
        assert_eq!(
            reduced.clamp_motion_profile(UiMotionProfile::Normal),
            UiMotionProfile::Reduced
        );
        // 系统偏好不能把用户主动关闭的动效重新打开。
        assert_eq!(
            reduced.clamp_motion_profile(UiMotionProfile::Off),
            UiMotionProfile::Off
        );
        assert_eq!(
            reduced.clamp_motion_profile(UiMotionProfile::Reduced),
            UiMotionProfile::Reduced
        );
        assert_eq!(
            prefs(false, false).clamp_motion_profile(UiMotionProfile::Fast),
            UiMotionProfile::Fast
        );
    }

    #[test]
    fn reduce_transparency_forces_opaque_surfaces() {
        assert_eq!(prefs(false, true).surface_opaque(0.4), 1.0);
        assert_eq!(prefs(false, false).surface_opaque(0.4), 0.4);
    }
}
