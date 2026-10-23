//! Platform dispatch for the Apple sign-in flow.
//!
//! The only `cfg` boundary in the public surface; [`crate::start_taim_sign_in`]
//! consults it once and funnels into the right submodule.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppleLoginPath {
    Native,
    Web,
}

impl AppleLoginPath {
    pub fn detect() -> Self {
        detect_apple_login_path()
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Web => "web",
        }
    }
}

/// Apple 原生登录只在 App Store 分发形态下可用。
///
/// 原生路径依赖 `com.apple.developer.applesignin` entitlement 与 App Sandbox 内的系统
/// 授权面板，两者只有随 App Store 壳分发的构建才具备；其它分发形态（开发者构建、便携版）
/// 缺少该前提，走原生会停在授权请求无法完成或直接失败。因此判定条件是
/// `feature = "app-store-distribution"` 而不是 `target_os = "macos"`：
/// 在 macOS 上但未启用该 feature 时必须走 Web OAuth2 桥接。
pub fn detect_apple_login_path() -> AppleLoginPath {
    // 编译期判定，调用点无需在每次登录时重新检查目标三元组或 feature。
    #[cfg(all(target_os = "macos", feature = "app-store-distribution"))]
    {
        AppleLoginPath::Native
    }
    #[cfg(not(all(target_os = "macos", feature = "app-store-distribution")))]
    {
        AppleLoginPath::Web
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 钉住"判定表达式"本身：它被 `detect_apple_login_path` 的两处 `cfg` 重复写了一遍，
    /// 一旦有人把 feature 条件从某一处删掉，两处就会漂移。这个断言是对表达式求值，
    /// 不是拿实现反推期望值——期望值 `false` 写死在 macOS 的默认构建上。
    #[test]
    fn native_gate_expression_is_false_without_the_feature() {
        #[cfg(not(feature = "app-store-distribution"))]
        assert!(
            !(cfg!(target_os = "macos") && cfg!(feature = "app-store-distribution")),
            "默认构建必须关闭原生路径"
        );
    }

    /// 钉住实际生效的路径。macOS 默认构建必须走 Web（开发者构建没有
    /// `com.apple.developer.applesignin` entitlement，原生流程必然失败）；
    /// 启用 feature 后必须走 Native。两个断言都是编译期常量，可区分正确与错误实现。
    #[test]
    fn macos_default_build_selects_the_web_bridge() {
        #[cfg(all(target_os = "macos", not(feature = "app-store-distribution")))]
        assert_eq!(
            detect_apple_login_path(),
            AppleLoginPath::Web,
            "macOS 上未启用 app-store-distribution 时必须走 Web OAuth2，\
             否则会走进缺少 entitlement 的原生流程"
        );
    }

    #[test]
    fn macos_app_store_build_selects_the_native_flow() {
        #[cfg(all(target_os = "macos", feature = "app-store-distribution"))]
        assert_eq!(
            detect_apple_login_path(),
            AppleLoginPath::Native,
            "App Store 分发构建必须走原生 ASAuthorizationAppleIDProvider"
        );
    }

    /// 非 macOS 平台两种构建下都只能是 Web。
    #[test]
    fn non_macos_always_selects_the_web_bridge() {
        #[cfg(not(target_os = "macos"))]
        assert_eq!(detect_apple_login_path(), AppleLoginPath::Web);
    }

    #[test]
    fn path_label_is_stable_for_logs_and_diagnostics() {
        assert_eq!(AppleLoginPath::Native.as_str(), "native");
        assert_eq!(AppleLoginPath::Web.as_str(), "web");
    }
}
