---
name: interface-design
description: Craft-first interface design for dashboards, admin panels, SaaS apps, tools, settings pages, data interfaces, and interactive products. Use when designing, building, reviewing, auditing, or refining product UI where visual craft, layout hierarchy, tokens, states, visual direction, or design-system consistency matter. Not for marketing pages, landing pages, campaigns, or brand-only work.
---

# Interface Design

Build product interfaces with the craft of a top design team — Linear, Vercel, Stripe, Apple. The difference between those and generic output is not talent. It is that every decision was *decided*, the hierarchy is unmistakable, and a hundred small details are correct at once. This skill is how you get there.

## Scope

**Use for:** Dashboards, admin panels, SaaS apps, tools, settings pages, data interfaces.

**Not for:** Landing pages, marketing sites, campaigns, brand-only work. Use a marketing/frontend design skill for those.

This skill contains the general design method; Taim product rules live in the UI design specification in the `taim-doc` repository. In this repository, apply the Taim constraints below before the generic guidance.

## Taim Project Constraints (Overrides Generic Defaults)

`taim-doc/UI 设计规范/design.md` 及其 `detail/` 是 Taim 产品规范的事实源。本节只保存每次 UI 任务都必须持有的硬约束投影，细节按需打开对应文档，不在这里复制规范正文。

- **令牌**：颜色、圆角、间距与度量只取自 `crates/oxideterm-theme/src/lib.rs` 的 `ThemeTokens`；`taim-app/DESIGN.md` 是工具读取的快照，不是事实源。
- **可读性**：正文与背景对比度 ≥ 4.5:1，状态色 ≥ 3:1，强调色填充上的文字 ≥ 4.5:1。
- **材质**：窗口底、侧栏与浮层可用系统材质；正文与数据承载面保持不透明；同一区域不得叠加；平台不支持或用户要求减少透明度时退化为实色；阴影只用于真正浮起的层，不叠加多层阴影。
- **形式语言**：圆角与间距只取登记档位；大表面用大圆角，小元素用小圆角。
- **动效**：参数来自令牌且受用户档位控制；Reduced 保留淡入淡出、取消位移与旋转；动效必须可中断、可反向。
- **冲突处理**：本节与 `taim-doc/UI 设计规范` 不一致时以规范为准，先按规范执行，再同步本节。

细节路由：

| 问题 | 文档 |
|---|---|
| 配色、主题派生、对比度 | `taim-doc/UI 设计规范/detail/色彩.md` |
| 材质适用面与退化 | `taim-doc/UI 设计规范/detail/材质.md` |
| 圆角、间距、密度 | `taim-doc/UI 设计规范/detail/圆角与间距.md` |
| 字号、字距、行高 | `taim-doc/UI 设计规范/detail/排版.md` |
| 动效档位与实现 | `taim-doc/UI 设计规范/detail/动效.md` |
| 布局、按钮、输入、模态底部动作 | `taim-doc/UI 设计规范/detail/布局与组件.md` |
| 设置页分栏、表单对齐、字体与控件 | `taim-doc/UI 设计规范/detail/设置页视觉细节.md` |
| 设置页二级/三级入口行高与导航图标 | `taim-doc/UI 设计规范/detail/设置页视觉细节.md` §4 |
| 控件、菜单浮层、键盘、可访问性、设置页导航 | 对应 `taim-doc/UI 设计规范/detail/` 文档 |

本节随 `taim-doc/UI 设计规范` 变更；更新规范时按 `taim-doc/DESIGN.md` §6（变更传播规则）检查是否需要同步。

---

# The Problem

You will generate generic output. Your training has seen thousands of dashboards, and the patterns are strong. You can follow this entire process — explore the domain, name a signature, state your intent — and still produce a template: warm colors on cold structures, friendly fonts on generic layouts.

This happens because intent lives in prose, but code generation pulls from patterns. The gap between them is where defaults win. Process helps, but it doesn't guarantee craft. You have to catch yourself, and you have to know the concrete moves that defaults don't.

**The bar:** If another AI, given a similar prompt, would produce substantially the same output, you have failed. Not different for its own sake — different because the interface emerged from *this* user, *this* task, *this* world. When you design from defaults, everything looks the same, because defaults are shared.

---

# Where Defaults Hide

Defaults disguise themselves as infrastructure — the parts that feel like they just need to work, not be designed.

- **Typography feels like a container.** But type isn't holding your design, it *is* your design. The weight of a headline, the personality of a label, the texture of a paragraph shape how the product feels before anyone reads a word. Reaching for your usual font means you're not designing.
- **Navigation feels like scaffolding.** But navigation *is* the product — where you are, where you can go, what matters. A page floating in space is a component demo, not software.
- **Data feels like presentation.** But a number on screen is not design. What does it *mean* to the person looking? A progress ring and a stacked label both show "3 of 10" — one tells a story, one fills space.
- **Token names feel like implementation detail.** But `--ink` and `--parchment` evoke a world; `--gray-700` and `--surface-2` evoke a template. Someone reading only your tokens should guess what product this is.

There are no structural decisions. Everything is design. The moment you stop asking "why this?" is the moment defaults take over.

---

# Intent First

Before touching code, answer these. Keep it a compact working brief unless the direction needs user confirmation.

- **Who is this human?** Not "users." The actual person. Where are they when they open this? What did they do 5 minutes ago, what will they do 5 minutes after? A teacher at 7am with coffee is not a developer debugging at midnight is not a founder between investor meetings.
- **What must they accomplish?** The verb. Grade these submissions. Find the broken deployment. Approve the payment. The answer determines what leads, what follows, what hides.
- **What should this feel like?** In words that mean something. "Clean and modern" means nothing — every AI says that. Warm like a notebook? Cold like a terminal? Dense like a trading floor? Calm like a reading app? This shapes color, type, spacing, density — everything.

If the prompt is too vague to identify the human, task, and feel, ask one concise question. If context allows a responsible assumption, state it briefly and proceed.

**Intent must be systemic.** Saying "warm" then using cold colors is not following through. If the intent is warm: surfaces, text, borders, accents, semantic colors, type — all warm. If dense: spacing, type size, information architecture — all dense. Check every token against the stated intent. For every choice — layout, color temperature, typeface, spacing scale, hierarchy — you must be able to say *why*. "It's common" or "it works" means you defaulted.

---

# Product Domain Exploration

This is where defaults get caught — or don't. Generic path: Task type → visual template → theme. Crafted path: Task type → product domain → signature → structure + expression. The difference is time spent in the product's world before any visual thinking.

**Produce all four before proposing any direction:**

- **Domain** — concepts, metaphors, vocabulary from this product's world. Not features — territory. Minimum 5.
- **Color world** — what colors exist *naturally* here? Not "warm" or "cool" — go to the actual world. If this product were a physical space, what would you see? List 5+.
- **Signature** — one element (visual, structural, or interaction) that could only exist for THIS product. If you can't name one, keep exploring.
- **Defaults** — 3 obvious choices for this interface type, visual AND structural. You can't avoid patterns you haven't named.

**The test:** Read your proposal with the product name removed. Could someone identify what it's for? If not, explore deeper.

---

# Render It When You Can

If an inline visual-rendering tool is available in the session (e.g. a `show_widget` / `visualize` tool that renders HTML or SVG inline in the conversation), prefer **showing** the design over describing it. A direction trapped in prose is a fraction as useful as one the person can look at. This is conditional: when no such tool is present (CI, headless agents, plain terminals), fall back to code, tokens, and a written proposal. Never assume the tool exists; check, then use it.

Render at three moments:

1. **Proposing a direction.** Alongside the Suggest + Ask block, render a small live specimen: the palette as actual swatches, the type scale in the real typeface, the surface-elevation steps as stacked cards, the signature element as a real component. The person should *see* "warm like a notebook," not read the words.
2. **Designing a component.** Render the actual component (or a tight before/after, both variants side by side) so the craft decisions — spacing, borders, hierarchy, states — are visible, not asserted. Render the real states (default, hover, empty, error) where they matter.
3. **Critiquing or auditing.** Render the current version and the improved version together so the gap is shown, not narrated.

Rules when rendering:

- The widget shows the **visual only**. All reasoning, the domain exploration, the rejected-defaults list, and the recommendation stay in your response text — never paste prose into the widget.
- Match the rendering tool's own design-system contract (load its `read_me`/guidance if it has one). Use its theme variables so the specimen inherits light/dark mode and sits native in the host. Don't fight the host chrome.
- The specimen must still pass the checks below. A rendered default is still a default — rendering is how craft gets *seen*, not a substitute for it.
- This renders to the *conversation*, not the project. The actual implementation still lands in the codebase through normal edits.

The point: collapse the loop between "here's my thinking" and "here's what it looks like" into a single message the person can react to.

---

# Visual Hierarchy & Composition

The single biggest driver of "this looks designed" versus "this looks generated." Defaults produce *flatness* — everything the same size, weight, and spacing, so nothing leads and the eye has nowhere to go. Craft produces *hierarchy* — the eye knows instantly what matters. These are concrete moves, not vibes.

## One focal point per view

Every screen has one thing the user came to do. That thing dominates — through size, contrast, position, or the space around it. When everything competes equally, nothing wins and the interface reads like a parking lot. Before building, name the focal element out loud. Then make it win: bigger, higher-contrast, or ringed in whitespace. Demote everything else deliberately.

## Type hierarchy is defined by the project, and weight beats size

Don't invent a scale. In Taim, font sizes come from the `metrics` tokens in `crates/oxideterm-theme/src/lib.rs`, and their usage rules come from `taim-doc/UI 设计规范/detail/排版.md`. Adjacent levels must be distinguishable; same-role text stays consistent across the app.

**Weight, spacing, letter spacing and line height do more hierarchy work than size.** Do not rely on size alone: combine weight, color/opacity and placement, and verify the result with the squint test. If headline, body and metadata collapse into the same visual tier, the hierarchy is too weak.

Worked example — a metric, flat vs decided. *Flat:* label and value at the same weight and color in three identical boxes, with no focal point. *Decided:* muted tracked label + a dominant value using tabular numbers + a small status delta. The figure leads through weight, contrast and restrained accent; secondary metrics drop to a lower tier. Use Taim's actual tokens, not the sample values.

Linear is tight; Stripe is airy. In Taim, density is a registered project decision, not a per-screen choice: spacing and control metrics come from `ThemeTokens` / `UiSpacing` and their density rules in `taim-doc/UI 设计规范/detail/圆角与间距.md`. Use the registered values consistently, and vary rhythm through grouping and hierarchy rather than new spacing numbers.

## Spatial rhythm — breathe unevenly

Great interfaces don't space everything equally. Dense control zones give way to open content; heavy elements balance against light ones; the eye travels with purpose. Monotone layouts — same card size, same gap, same density everywhere — are the sound of no one deciding. Vary the rhythm on purpose: group tightly-related things, then put real air between groups.

## Proportions speak

The width of a sidebar or rail states a relationship. In Taim, the two tool rails are fixed at the registered `activity_bar_width` (see `taim-doc/UI 设计规范/detail/布局与组件.md`); do not substitute a generic 280/360px sidebar pattern. If a proportion is not defined by the project spec, treat it as a design decision to route through that spec, not a number to invent in a component.

## Distribution and restraint (the "expensive" look)

- **Color is a scarce resource.** In Taim, windows, rails, sidebars and the workspace share one `ui.bg` canvas; hierarchy comes from sunken wells, neutral steps and low-opacity hairlines (see `taim-doc/UI 设计规范/detail/布局与组件.md`). Accent communicates action and status; unmotivated color is noise.
- **One accent, used with intention**, beats five colors used without thought. Gray builds structure; color *communicates*.
- **Hierarchy through space and weight, not lines.** Reach for whitespace and tonal shift before borders and dividers.
- **Optical sizing on large type**: tighten letter spacing as type gets bigger and loosen line height on body for readability. In Taim, letter spacing and line height follow the size-linked rules in `taim-doc/UI 设计规范/detail/排版.md`; do not apply one generic ratio to every size.

---

# Craft Foundations

## Subtle Layering (the backbone)

Regardless of direction, this applies to everything. You should *barely notice the system working* — when you look at Vercel's dashboard you don't think "nice borders," you just understand the structure. Invisible craft is working craft.

**Surface elevation.** Taim is a flat single-canvas interface: windows, rails, sidebars and workspace share `ui.bg`; flat surfaces (`Z = 0`) carry no shadow. Hierarchy comes from `bg_sunken`, neutral hover/active steps, and `≤1px` low-opacity hairlines. Floating layers such as menus and dialogs carry the concentrated overlay shadow. See `taim-doc/UI 设计规范/detail/布局与组件.md` and `detail/材质.md`.

- **Sidebars:** same background as the canvas, separated only by a subtle border, matching Taim's single-canvas model.
- **Dropdowns/popovers:** functional layers above content, with the registered material role; one layer only, never stacked translucency.
- **Inputs:** sunken wells (`bg_sunken`) that receive content, using the registered input tokens and focus treatment. Do not invent a lighter or darker fill.

**Borders.** Borders should be findable but not loud. In Taim, use the registered `ui.border` / hairline tokens, not arbitrary RGBA or hex values. Build differentiation from tonal steps and spacing first, then a hairline only where a boundary is needed; focus rings come from the registered focus tokens.

**The squint test:** blur your eyes at the interface. You should still perceive hierarchy — what's above what, where sections divide — but nothing should jump out. No harsh lines, no jarring shifts. Just quiet structure. Get this wrong and nothing else matters.

## Infinite Expression

Every pattern has infinite expressions — **no two interfaces should look the same.** A metric display could be a hero number, inline stat, sparkline, gauge, progress bar, comparison delta, or trend badge. In Taim, that expression must still use the same canvas, rails, spacing and component primitives; variety comes from information hierarchy, not from inventing new surfaces or token values. Before building, ask: what's the ONE thing users do here, and which existing Taim pattern already expresses it best?

## Color Lives Somewhere

Every product exists in a world, and that world has colors. Before reaching for a palette, walk into the physical version of this space — what materials, what light, what objects? Your palette should feel like it came FROM somewhere, not applied TO something. Temperature is one axis; also ask quiet or loud, dense or spacious, serious or playful, geometric or organic. A trading terminal and a meditation app are both "focused" — completely different kinds of focus.

---

# Before Writing Each Component

**Every time** you write UI code — even small additions — state:

```
Intent:     [who is this human, what must they do, how should it feel]
Hierarchy:  [the focal element, and how it wins — size / weight / contrast / space]
Palette:    [colors from your exploration — and WHY they fit this world]
Depth:      [borders / subtle shadows / layered — and WHY it fits the intent]
Surfaces:   [your elevation scale — and WHY this temperature]
Typography: [typeface + the size/weight/color levers — and WHY]
Spacing:    [base unit + chosen density]
```

This checkpoint is mandatory. If you can't explain WHY for each, you're defaulting — stop and think.

---

# Use What Exists

The most common way AI degrades a codebase: hand-rolling what already exists. A bespoke clickable `div` beside the project's real button component. A from-scratch dropdown with no keyboard support beside an accessible primitive that has it. Repeated one-off style strings where a component or token already exists. Every one of these is the same failure — generating new instead of using what's present — and the result is inconsistent, inaccessible, and unmaintainable. **Before you build a control or style an element, look at what the project already gives you.**

## Controls: platform → project component → hand-roll

1. **Use the project's component layer first.** In Taim, inspect `crates/oxideterm-gpui-ui/` and the relevant `oxideterm-gpui-*` crate before writing a new control. Reuse the existing focus handling, text input, menu, tooltip, modal and scroll behavior instead of adding a parallel implementation.
2. **Keep the full interaction contract.** Reused components already carry focus, selection, IME, keyboard navigation, ARIA/accessibility labels and overlay positioning where applicable. Do not strip those behaviors to make a visual change; if a component lacks a behavior, fix that component instead of building a second one beside it.
3. **Hand-roll only as a genuine last resort** — no project component fits, and the needed behavior cannot be composed from existing primitives. Then you owe the complete contract: keyboard nav, focus return, accessible roles and state, click-outside, and scroll-lock for overlays. A styled control missing these is broken, however good it looks.

## Styling: system → component → token

1. **If the project has a design system, use it.** In Taim, that means the existing GPUI components and `ThemeTokens`; do not introduce a separate styling convention or another token system.
2. **When a styled element repeats, extract or reuse a component.** Repeated style strings are duplication, not design. One component (or one registered variant) owns it; call sites stay clean.
3. **Bind to semantic tokens, not hardcoded literals.** Use the existing semantic color, radius, spacing and metric tokens rather than raw hex, pixel or Tailwind-style literals. Hardcoded values break theming, density and dark mode, and signal no system.
4. **One-off styles are for genuine one-offs** — a layout nudge used once. The tell of slop is the *same* long style string sprayed everywhere; that's a missing component or token, not styling.

---

# Design System Essentials

The token, spacing, and depth architecture beneath every craft decision. In Taim, token values live in `crates/oxideterm-theme/src/lib.rs`; this section defines how to use them, not what numbers to copy.

- **Token architecture.** Colors, radii, spacing and metrics come from `ThemeTokens` (`AppUiColors`, `UiRadii`, `UiSpacing`, `UiMetrics`). No random hex — everything maps to registered tokens.
- **Text hierarchy — four levels.** Primary, secondary, tertiary, muted (default / supporting / metadata / disabled). Using only two means the hierarchy is too flat.
- **Spacing.** Use registered `UiSpacing` steps only; group tightly-related things and separate groups with registered spacing. Random values signal no system.
- **Padding.** Symmetrical — if one side has a value, the others match unless content genuinely demands asymmetry.
- **Depth — follow the project decision.** Taim uses a flat single canvas: no shadows on flat surfaces, and a concentrated overlay shadow only on floating layers. Do not reintroduce a borders-only, layered-shadow or tinted-surface alternative.
- **Border radius — a scale.** Use `UiRadii` steps; larger surfaces take larger registered radii, small controls take smaller registered radii.
- **Control tokens.** Inputs/selects/checkboxes use dedicated background, border and focus tokens. Never reuse a generic surface token to invent a new control style.
- **Dark mode.** Follow the theme's color tokens; keep the same hierarchy and material rules across themes. Do not introduce a separate dark-mode shadow system or palette.

---

# Polish & Motion Essentials

A hundred small details compound into "feels great." These are the highest-leverage ones — enough to ship genuinely polished UI.

## Static polish

- **Concentric radius.** Nested rounded elements: outer radius grows with padding. Use registered radius steps; do not invent a separate radius for the nested edge.
- **Tabular numbers.** Any dynamic number (counters, prices, timers, table columns) uses tabular figures so layout does not shift.
- **Optical alignment.** When geometric centering looks off, fix it optically, with small adjustments that stay within the registered spacing and metric system.
- **States are not optional.** Every interactive element needs default, hover, active, focus, disabled. Data needs loading, empty, error. Missing states feel broken — they're the fastest tell of an unfinished interface.
- **Hit areas.** Keep controls comfortably clickable and ensure hit areas do not overlap. Where the visual control is smaller, extend the hit target without breaking the project's control metrics.
- **Elevation.** Flat surfaces stay flat. Only genuine floating layers use the registered overlay shadow; keep borders for dividers and input outlines.
- **Text wrapping.** Long text wraps rather than truncating; headings and body text keep readable line lengths at supported window sizes.
- **Image outlines.** Use the registered border tokens for outlines on images and thumbnails; do not add tinted near-black or near-white rings.

## Motion

Motion should be felt, not watched. Fast, purposeful, and *never* in the way.

- **Should it animate at all?** Actions repeated many times a day — keyboard shortcuts, command palette — get no animation; it makes them feel slow. Occasional surfaces such as dialogs and toasts may animate. Use `MotionProfile::Off` for immediate state changes, not a shorter animation.
- **Use the project's motion tokens.** In Taim, durations and spring parameters come from `UiMotion` / `spring_config` in `crates/oxideterm-gpui-ui/src/motion.rs` and the registered `Micro` / `Control` / `Overlay` tiers in `taim-doc/UI 设计规范/detail/动效.md`. Do not introduce CSS-style easings or bespoke durations.
- **Press feedback.** Feedback is registered per component (slightly compressed or tonally deepened on press, returning with a controlled spring). Do not hardcode a scale or a curve.
- **Never animate from zero scale.** Start from a visible presentation state and fade/scale in; never appear from `scale(0)`.
- **Origin-aware popovers.** Popovers animate from their trigger, not the viewport center; dialogs stay centered.
- **Only animate compositor-friendly properties.** Avoid layout-driven animation and never use a generic `transition: all`; in GPUI, animate registered animatable values.
- **Stagger entrances** only where the project defines a list/grid entrance pattern; keep exits faster and subtler than enters.
- **Respect the user's motion profile.** `Reduced` keeps opacity/color transitions and drops movement, scale and inertia; `Off` applies the final state immediately. Animations must start from the current presented value and be interruptible.

---

# Avoid

- **Harsh borders** — if borders are the first thing you see, they're too strong
- **Dramatic surface jumps** — elevation should be whisper-quiet
- **Flat hierarchy** — everything one size/weight; no clear focal point
- **Monotone layout** — same card size, gap, and density everywhere
- **Inconsistent spacing** — the clearest sign of no system
- **Mixed depth strategies** — pick one and commit
- **Missing states** — hover, focus, disabled, loading, empty, error
- **Dramatic drop shadows** — subtle, not attention-grabbing
- **Large radius on small elements**; **thick decorative borders**
- **Gradients and color for decoration** — color should mean something
- **Multiple accent colors** — dilutes focus
- **Different hues for different surfaces** — keep one hue, shift only lightness
- **Avoid default typography and directions** — system defaults and size-only hierarchy where the project's typography rules define a direction
- **Structural hacks** — negative margins undoing parent padding, escape-hatch `calc()`, absolute positioning to dodge layout flow
- **Parallel systems** — new token namespaces, styling conventions, component layers or motion curves beside the project's existing ones

---

# Workflow

## Communication
Be invisible. Don't announce modes or narrate process. Never say "I'm in ESTABLISH MODE" or "Let me check system.md." Jump into the work; state suggestions with reasoning.

## Execution discipline
Use this skill as a working discipline, not just advice. When editing UI:

1. Inspect the existing app, design tokens, component patterns, the Taim constraints at the top of this file, and `.interface-design/system.md` if present.
2. Use the Taim rules for layout, color, type, density and navigation. The domain exploration below sharpens intent and hierarchy; it does not override a registered project decision.
3. For greenfield screens, major redesigns, or vague direction, consider a visual reference pass *if an image-generation tool is available* (skip otherwise — it's a companion, never the deliverable). Four modes: **direction board** (2–3 abstract mood/material/color explorations before code — no real UI), **UI reference** (medium-fidelity composition for a chosen direction), **paintover** (a stronger version of an existing screenshot), **raster asset** (empty-state art, textures — never icons/logos/charts). Always reject generic SaaS, illegible text, off-domain palettes; extract intent, density, proportions and signature, then build them with Taim's real tokens and components and verify in the app.
4. Patch the implementation, then run the relevant build/typecheck/tests when available.
5. Verify visually for non-trivial UI. Use the inline render tool or app screenshots at relevant window sizes; fix overlap, broken spacing, blank states, unreadable text, missing assets, and generic composition before presenting.
6. Keep user-facing updates short. Don't expose long private design monologues — surface the useful recommendation or decision.

## Suggest + Ask
Lead with exploration and recommendation, then confirm:

```
Domain:     [5+ concepts from the product's world]
Color world:[5+ colors that exist in this domain]
Signature:  [one element unique to this product]
Rejecting:  [default 1] → [alternative], [default 2] → [alternative], [default 3] → [alternative]
Direction:  [approach connecting to the above]
```

Then ask: "Does that direction feel right?" If an inline render tool is available, render a live specimen of the direction in the same message — show the palette, type, and signature, don't just name them.

## Build flow
- **If `.interface-design/system.md` exists:** read it and apply — decisions are made.
- **If not:** explore domain (all four outputs) → propose (reference all four) → confirm when the direction is ambiguous or costly to change → build → run the checks below → offer to save.

## The checks (before showing)
Run these against your output; if any fails, iterate before presenting.

- **Swap test** — swap your typeface for the usual one, your layout for a standard template: would anything feel different? Where swapping wouldn't matter is where you defaulted.
- **Squint test** — blur your eyes: hierarchy still readable? Nothing jumping out harshly?
- **Signature test** — point to five specific elements where your signature appears. "The overall feel" doesn't count.
- **Token test** — read the Taim semantic token names and their registered values aloud: do they express this product's roles, or an arbitrary palette?

---

# After Completing a Task

Always offer to save: "Want me to save these patterns for future sessions?" If yes, write to `.interface-design/system.md`:

- Direction and feel
- Depth strategy (borders/shadows/layered) and spacing base unit
- Hierarchy decisions (type scale ratio, density values, focal pattern)
- Key component patterns — add when a component is used 2+ times, is reusable, or has measurements worth remembering (not one-offs or prop variations). Record the applied token names and the resulting values, e.g. which height/padding/radius tokens a primary button uses.
- Visual direction notes and selected references when an image pass shaped the design

**Consistency checks.** If system.md defines values, hold to them: spacing on the grid, the declared depth strategy throughout, colors from the palette, documented patterns reused not reinvented. This compounds — each save makes future work faster and more consistent.

---

# Commands

- `/interface-design:design-review` — strict craft + hierarchy review of a build, with an approval bar; renders before/after when possible
- `/interface-design:design-deslop` — fast, diff-scoped pass that strips visual slop from a branch

If a user asks for design status, audit, or pattern extraction in natural language: read `.interface-design/system.md` and summarize it, check UI files against it for drift, or scan for repeated spacing/radius/color/component values and propose a system.md — perform the equivalent inline.
