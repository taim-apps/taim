---
name: Taim Desktop Design Tokens (Snapshot)
description: 令牌快照，仅供工具读取；规范正文见 taim-doc 的 UI 设计规范
colors:
  accent: "#ea580c"
  canvas-dark: "#09090b"
  canvas-light: "#ffffff"
  neutral-sunken-dark: "#050506"
  neutral-sunken-light: "#f2f3f5"
  border-dark: "#2e2e33"
  border-light: "#e2e4e8"
  text-dark: "#f4f4f5"
  text-light: "#1f2328"
  text-muted-dark: "#a1a1aa"
  text-muted-light: "#656d76"
typography:
  body:
    fontFamily: "SF Pro Text"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: "18px"
  headline:
    fontFamily: "SF Pro Text"
    fontSize: "18px"
    fontWeight: 600
    lineHeight: "24px"
  title:
    fontFamily: "SF Pro Text"
    fontSize: "14px"
    fontWeight: 600
    lineHeight: "20px"
  label:
    fontFamily: "SF Pro Text"
    fontSize: "12px"
    fontWeight: 500
    lineHeight: "16px"
  mono:
    fontFamily: "JetBrains Mono"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: "16px"
rounded:
  xs: "2px"
  sm: "4px"
  md: "6px"
  lg: "10px"
spacing:
  one: "4px"
  two: "8px"
  three: "12px"
  icon-gap: "8px"
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    rounded: "{rounded.md}"
    height: "32px"
    padding: "0 12px"
  button-compact:
    height: "28px"
    rounded: "{rounded.md}"
    padding: "0 10px"
  input-default:
    height: "32px"
    rounded: "{rounded.md}"
    padding: "0 10px"
---

# Taim 桌面端设计令牌快照

本文件只保留令牌快照，不再是设计规范正文。

- **规范正文**：`taim-doc` 仓库的 `UI 设计规范/design.md`（总纲）及其 `detail/` 细节文档。
- **令牌事实源**：`crates/oxideterm-theme/src/lib.rs` 的 `ThemeTokens`（`AppUiColors`、`UiRadii`、`UiSpacing`、`UiMetrics`）。
- **取值说明**：上方 frontmatter 是默认主题下的快照，仅供设计工具读取；与代码不一致时以代码为准。
