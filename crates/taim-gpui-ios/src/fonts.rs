//! iOS 启动期字体注册：模拟器上 CoreText 无法解析默认 UI 字体与 GPUI 的回退栈，
//! 启动首帧排版会 panic。复用桌面端已内置的终端字体作为可用的系统内字体。

use std::borrow::Cow;

use anyhow::Result;
use gpui::App;

const IOS_UI_FONT: &[u8] = include_bytes!(
    "../../oxideterm-gpui-app/resources/fonts/JetBrainsMono/JetBrainsMonoNerdFontMono-Subset-Regular.ttf"
);

/// 注册可在 iOS / iPadOS 模拟器与真机稳定解析的内嵌字体。
pub(crate) fn register_ios_fonts(cx: &mut App) -> Result<()> {
    cx.text_system()
        .add_fonts(vec![Cow::Borrowed(IOS_UI_FONT)])
}

/// 与 `register_ios_fonts` 注册的字体内置家族名一致。
pub(crate) const IOS_UI_FONT_FAMILY: &'static str = "JetBrainsMono NFM";

/// 将 iOS 主题的默认 UI 与正文族指向已注册的内嵌字体，避免首帧解析失败。
pub(crate) fn ios_theme_tokens(
    mut tokens: oxideterm_theme::ThemeTokens,
) -> oxideterm_theme::ThemeTokens {
    tokens.metrics.font_family = IOS_UI_FONT_FAMILY;
    tokens.metrics.markdown_body_font_family = IOS_UI_FONT_FAMILY;
    tokens
}
