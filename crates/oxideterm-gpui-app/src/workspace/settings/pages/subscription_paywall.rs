// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 付费墙：订阅档位（月付 / 年付双卡）与 AI 额度包（一次性商品卡）。
//!
//! 两条产品线各有入口，各自的弹窗里只出现自己那条线的商品：
//! 入口决定 `payment.paywall_product_line`，渲染按它取商品。
//!
//! 订阅形态对齐 Termius 式宽弹窗：标题 + 两张价格卡横排，
//! 每张卡自带档位名、价格、权益与购买按钮，整卡可点切换周期。
//! 自动续订说明与条款链接不渲染：Apple 系统购买面板已明示，
//! 弹窗内重复只会挤占价格与权益的空间。
//!
//! 弹窗是工作区级入口，由 `payment.subscription_dialog_open` 驱动挂载。

use super::*;
use crate::workspace::payment::PaywallProductLine;
use gpui::{AnimationExt, StatefulInteractiveElement};
use rust_decimal::Decimal;
use taim_pay::catalog::{BillingPeriod, CatalogEntry};

// 宽弹窗：双卡并排需要横向空间；高度随内容自适应，不再锁死纵向尺寸。
pub(in crate::workspace) const SUBSCRIPTION_PAYWALL_WIDTH: f32 = 760.0;
// 大圆角：覆盖 `dialog_content` 默认的中圆角，与卡片形成两级圆角层次。
pub(in crate::workspace) const SUBSCRIPTION_PAYWALL_RADIUS: f32 = 18.0;
// 非悬停卡淡化透明度：悬停联动时只降对方卡整体不透明度，不改底色。
pub(in crate::workspace) const SUBSCRIPTION_PAYWALL_DIM_OPACITY: f32 = 0.55;
// 加载占位最小高度：通用值只防弹窗塌成一行小字，不硬凑双卡高度。
pub(in crate::workspace) const SUBSCRIPTION_PAYWALL_LOADING_MIN_HEIGHT: f32 = 160.0;

/// 额度包是否要显示「买到多少额度」。
///
/// 额度 = 支付额 × 发放比例。额度包是 1:1 发放，此时额度金额与支付额相等，
/// 写出来是「买 ¥50 得 ¥50 额度」，与价格一一对应，不产生"亏了"的观感。
///
/// 比例不为 1 时不显示额度金额：订阅赠送额度正是这个形态，把它和一次性
/// 额度包放进同一套展示里，用户会算出"付 $5 得 $2，亏了"。
///
/// 比例缺失时按 1:1 处理：额度包本身就是一次性充值包，平台默认全额发放；
/// 后端真按别的比例发放时，商品定义里会带着那个比例。
pub(in crate::workspace) fn ai_pack_shows_quota_amount(grant_ratio: Option<Decimal>) -> bool {
    let ratio = match grant_ratio {
        Some(value) if value > Decimal::ZERO => value,
        // 比例配错时宁可不显示：猜一个比例会给出错误的额度。
        Some(_) => return false,
        // 比例缺失时按 1:1 处理：额度包本身就是一次性充值包，平台默认全额发放。
        None => Decimal::ONE,
    };
    ratio == Decimal::ONE
}

impl WorkspaceApp {
    pub(in crate::workspace) fn render_subscription_paywall_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // 只取当前产品线的商品：订阅入口只列订阅档位，额度包入口只列额度包。
        // 两条线混排会让用户在额度不足时先看到订阅档位，误以为必须续订才能用 AI。
        let monthly = self.payment.subscription_offering_for(BillingPeriod::Monthly);
        let annual = self.payment.subscription_offering_for(BillingPeriod::Annual);
        let discount = self.payment.annual_discount_percent();
        let packs = self.payment.paywall_ai_pack_entries();
        let busy = self.payment.operation.is_some();
        let catalog_loading = self.payment.subscription_catalog_loading();

        let backdrop = dismissible_dialog_backdrop().on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _event, _window, cx| {
                this.close_payment_panel(cx);
                cx.stop_propagation();
            }),
        );
        let form = overlay_content_boundary(
            dialog_content(&self.tokens)
                .flex()
                .flex_col()
                .w(px(SUBSCRIPTION_PAYWALL_WIDTH))
                .max_w(relative(0.94))
                .rounded(px(SUBSCRIPTION_PAYWALL_RADIUS))
                // 弹窗底用面板色、卡用卡片色：亮色下弹窗稍灰、卡更白；
                // 暗色下同理拉开层次，不硬编码颜色全走主题。
                .bg(rgb(self.tokens.ui.bg_panel))
                .child(self.subscription_paywall_header(cx))
                .child(self.subscription_paywall_body(
                    monthly.as_ref(),
                    annual.as_ref(),
                    discount,
                    &packs,
                    busy,
                    catalog_loading,
                    cx,
                )),
        );
        backdrop.child(form).into_any_element()
    }

    /// 标题区：无底色无分隔线，标题与副文案居中，关闭按钮右上绝对定位。
    ///
    /// 外壳用了大圆角，顶部也要跟随放大，
    /// 否则面板底色会从直角缝里露出来。
    ///
    /// 标题与副文案按产品线分开：订阅入口讲的是周期与权益，
    /// 额度包入口讲的是买到的额度与有效期。
    fn subscription_paywall_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let (title_key, subtitle_key) = match self.payment.paywall_product_line {
            PaywallProductLine::Subscription => (
                "settings_view.account.subscription_title",
                "settings_view.account.subscription_subtitle",
            ),
            PaywallProductLine::AiPack => (
                "settings_view.account.ai_pack_title",
                "settings_view.account.ai_pack_subtitle",
            ),
        };
        div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .rounded_t(px(rounded_shell_child_radius(
                SUBSCRIPTION_PAYWALL_RADIUS,
            )))
            .px(px(32.0))
            .pt(px(32.0))
            .pb(px(8.0))
            .gap(px(8.0))
            .child(
                div()
                    .absolute()
                    .top(px(16.0))
                    .right(px(16.0))
                    .child(self.workspace_icon_action_button(
                        LucideIcon::X,
                        14.0,
                        rgb(self.tokens.ui.text_muted),
                        IconButtonOptions {
                            hover_background: Some(rgb(self.tokens.ui.bg_hover)),
                            ..IconButtonOptions::opaque_toolbar(28.0, ButtonRadius::Sm)
                        },
                        |this, _event, _window, cx| {
                            this.close_payment_panel(cx);
                            cx.stop_propagation();
                        },
                        cx,
                    )),
            )
            .child(
                dialog_title(
                    &self.tokens,
                    self.i18n.t(title_key),
                )
                .w_full()
                .text_align(gpui::TextAlign::Center)
                .text_size(px(22.0)),
            )
            .child(
                dialog_description(
                    &self.tokens,
                    self.i18n.t(subtitle_key),
                )
                .w_full()
                .text_align(gpui::TextAlign::Center),
            )
            .into_any_element()
    }

    /// 双卡横排主体：卡内自带购买按钮，无底部操作区。
    ///
    /// 弹窗底用面板色、卡用卡片色：亮色下弹窗稍灰、卡更白；
    /// 暗色下同理拉开层次，不硬编码颜色全走主题。
    ///
    /// 主体只展示当前产品线的商品：订阅档位（周期卡）或 AI 额度包（一次性商品卡）。
    ///
    /// 两条线各有入口，各自的弹窗里只该出现自己那条线的商品：混排会让用户
    /// 在额度不足时先看到订阅档位，误以为必须续订才能用 AI。
    fn subscription_paywall_body(
        &self,
        monthly: Option<&(String, &taim_pay::catalog::Offering)>,
        annual: Option<&(String, &taim_pay::catalog::Offering)>,
        discount: Option<u32>,
        packs: &[&CatalogEntry],
        busy: bool,
        catalog_loading: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut body = oxideterm_gpui_ui::modal::modal_body(&self.tokens)
            .id("subscription-paywall-scroll")
            .flex_1()
            .min_h(px(0.0))
            .selectable_overflow_y_scrollbar(
                &self.selectable_text_scroll_handle("subscription-paywall-scroll"),
            )
            .bg(rgb(self.tokens.ui.bg_panel))
            // 双卡整体留白：左右与下方取 48px（32px 基准放大 50%），顶部保持 32px。
            .px(px(48.0))
            .pt(px(32.0))
            .pb(px(48.0))
            .gap(px(16.0))
            // 外壳大圆角下 GPUI 的 overflow 是矩形裁剪：底部 body 必须内收圆角，
            // 否则方形底色会从圆角外露出来（顶部 header 已同样处理）。
            .rounded_b(px(rounded_shell_child_radius(
                SUBSCRIPTION_PAYWALL_RADIUS,
            )));
        if catalog_loading {
            // 加载中用通用行内占位：不硬凑双卡高度，产品与文案变化时仍成立；
            // 数据到后允许一次高度调整，比精确对齐更通用。
            body = body.child(oxideterm_gpui_ui::inline_loading_state(
                &self.tokens,
                self.render_loading_icon(
                    "subscription-paywall-loading",
                    16.0,
                    rgb(self.tokens.ui.text_muted),
                ),
                self.i18n
                    .t("settings_view.account.subscription_loading")
                    .to_string(),
                SUBSCRIPTION_PAYWALL_LOADING_MIN_HEIGHT,
            ));
        } else if monthly.is_none() && annual.is_none() && packs.is_empty() {
            body = body.child(
                div()
                    .w_full()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(
                        self.i18n
                            .t("settings_view.account.top_up_unavailable")
                            .to_string(),
                    ),
            );
        } else {
            if monthly.is_some() || annual.is_some() {
                let mut row = div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .gap(px(20.0));
                if let Some(offering) = monthly {
                    row = row.child(self.subscription_plan_card(
                        BillingPeriod::Monthly,
                        offering,
                        None,
                        busy,
                        cx,
                    ));
                }
                if let Some(offering) = annual {
                    row = row.child(self.subscription_plan_card(
                        BillingPeriod::Annual,
                        offering,
                        discount,
                        busy,
                        cx,
                    ));
                }
                body = body.child(row);
            }
            // 额度包是独立产品线，独占整个弹窗：不再额外加段标题，
            // 标题已由弹窗头部承担（见 `subscription_paywall_header`）。
            if !packs.is_empty() {
                body = body.child(self.ai_pack_cards(packs, busy, cx));
            }
        }
        body.into_any_element()
    }

    /// 单张价格卡：档位名、价格、权益、购买按钮，购买走各卡按钮。
    ///
    /// 月付取饱和蓝、年付取饱和绿：勾选图标、档位名与购买按钮用同一颜色，
    /// 卡内视觉统一；悬停时本卡边框切主题色粗边框、对方卡整体淡化，
    /// 悬停本身不加灰底只保持高亮。
    fn subscription_plan_card(
        &self,
        period: BillingPeriod,
        offering: &(String, &taim_pay::catalog::Offering),
        discount: Option<u32>,
        busy: bool,
        cx: &mut Context<Self>
    ) -> AnyElement {
        // 卡内统一色：月付饱和蓝、年付饱和绿（推荐档），按钮文字随底色走对应前景。
        // 饱和色随主题按卡片底保对比度推导，比通用状态色更贴合订阅卡底。
        let (accent, button_text, button_hover) = match period {
            BillingPeriod::Monthly => (
                self.tokens.ui.saturated_blue,
                self.tokens.ui.bg,
                self.tokens.ui.saturated_blue,
            ),
            BillingPeriod::Annual => (
                self.tokens.ui.saturated_green,
                self.tokens.ui.bg,
                self.tokens.ui.saturated_green,
            ),
        };
        let tier_key = match period {
            BillingPeriod::Monthly => "settings_view.account.subscription_monthly",
            BillingPeriod::Annual => "settings_view.account.subscription_annual",
        };
        let per_key = match period {
            BillingPeriod::Monthly => "settings_view.account.subscription_monthly_per",
            BillingPeriod::Annual => "settings_view.account.subscription_annual_per",
        };
        let product_id = offering.1.channel_product_id.clone();
        let cta = self
            .i18n
            .t("settings_view.account.subscription_cta")
            .replace("{{price}}", &offering.1.display_price);

        // 悬停联动：兄弟卡不用 `group_hover`（组悬停只对父子层级有效，
        // 同行兄弟卡绘制时对方命中区已出栈，淡化从不触发）。
        // 这里记显式悬停态直驱：本卡悬停时对方卡降不透明度。
        let peer = match period {
            BillingPeriod::Monthly => BillingPeriod::Annual,
            BillingPeriod::Annual => BillingPeriod::Monthly,
        };
        let hovered = self.payment.subscription_hovered_period == Some(period);
        let dimmed = self.payment.subscription_hovered_period == Some(peer);
        // 细边框常态、悬停加粗 3 倍：边框宽度参与布局，
        // 加粗时内边距等量收缩（21→19px），外框尺寸不变不抖动；
        // 单弹簧同时驱动边框宽度、边框色与对方卡淡化。
        let base_border = rgb(self.tokens.ui.border);
        let hover_border = rgba((accent << 8) | 0x33);
        // 单弹簧同时驱动高亮与淡化：目标 1 是本卡悬停、-1 是对方卡悬停、0 空闲，
        // 正半轴渐变边框色、负半轴渐变不透明度，中途换卡弹簧保速连续过渡。
        let spring_target = if hovered {
            1.0
        } else if dimmed {
            -1.0
        } else {
            0.0
        };
        let spring_id: &'static str = match period {
            BillingPeriod::Monthly => "paywall-monthly",
            BillingPeriod::Annual => "paywall-annual",
        };
        let card_id: &'static str = match period {
            BillingPeriod::Monthly => "paywall-card-monthly",
            BillingPeriod::Annual => "paywall-card-annual",
        };
        let mut card = div()
            .id(card_id)
            .flex_1()
            .min_w(px(0.0))
            .rounded(px(self.tokens.radii.lg))
            .border_1()
            .border_color(base_border)
            .bg(rgb(self.tokens.ui.bg_card))
            .p(px(21.0))
            .flex()
            .flex_col()
            .items_stretch()
            .gap(px(16.0))
            .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                let next = hovered.then_some(period);
                // 只认自己的进入、只清自己的悬停：对方卡进入会覆盖，
                // 避免退出事件误清对方刚写入的悬停态。
                if *hovered || this.payment.subscription_hovered_period == Some(period) {
                    this.payment.subscription_hovered_period = next;
                    cx.notify();
                }
            }))
            .with_spring(
                spring_id,
                gpui::SpringAnimation::new(gpui::SpringConfig::new(200.0, 25.0, 1.0))
                    .to(spring_target),
                move |card, value: f32| {
                    // 悬停侧允许弹簧超调：宽度超调时内边距等量回收，
                    // 边框加内边距恒为 22px，外框尺寸不动。
                    let highlight = value.max(0.0);
                    let dim = (-value).max(0.0);
                    let card = card
                        .border(px(1.0 + 2.0 * highlight))
                        .p(px(21.0 - 2.0 * highlight))
                        .border_color(
                            gpui::AnimationPhase(highlight.clamp(0.0, 1.0))
                                .interpolate_clamped(base_border, hover_border),
                        );
                    card.opacity(
                        gpui::AnimationPhase(dim.clamp(0.0, 1.0))
                            .interpolate_clamped(1.0, SUBSCRIPTION_PAYWALL_DIM_OPACITY),
                    )
                },
            );

        // 档位名 + 省钱徽标（仅年付）。
        let mut title_row = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(accent))
                    .child(self.i18n.t(tier_key).to_string()),
            );
        if let Some(percent) = discount {
            let label = self
                .i18n
                .t("settings_view.account.subscription_discount")
                .replace("{{percent}}", &percent.to_string());
            title_row = title_row.child(self.text_badge(label, accent));
        }
        card = card.child(title_row);

        // 价格：大数字 + 按期单位，字号拉开层次。
        card = card.child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(28.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(self.tokens.ui.text_heading))
                        .child(offering.1.display_price.clone()),
                )
                .child(
                    div()
                        .text_size(px(self.tokens.metrics.ui_text_sm))
                        .text_color(rgb(self.tokens.ui.text_muted))
                        .child(self.i18n.t(per_key).to_string()),
                ),
        );

        // 权益：无圈细勾与档位同色；行首顶部对齐，多行换行后仍贴第一行。
        let mut features = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(self.tokens.ui.text))
                    .child(
                        self.i18n
                            .t("settings_view.account.subscription_features_title")
                            .to_string(),
                    ),
            );
        // 权益三条：端到端加密同步、每周期 AI 余额、同一账号多设备同步。
        for feature_key in [
            "settings_view.account.subscription_feature_1",
            "settings_view.account.subscription_feature_2",
            "settings_view.account.subscription_feature_3",
        ] {
            features = features.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_shrink_0()
                            .mt(px(3.0))
                            .child(Self::render_lucide_icon(
                                LucideIcon::Check,
                                14.0,
                                rgb(accent),
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(self.tokens.metrics.ui_text_sm))
                            .text_color(rgb(self.tokens.ui.text))
                            .child(self.i18n.t(feature_key).to_string()),
                    ),
            );
        }
        card = card.child(features);

        // 购买按钮：与卡内统一色，整宽实心；被点的卡切转圈，对方卡只禁用。
        let purchasing = self
            .payment
            .is_purchasing_channel(&offering.1.channel_product_id);
        let buy_icon = if purchasing {
            self.render_loading_icon(
                match period {
                    BillingPeriod::Monthly => "paywall-buy-monthly-loading",
                    BillingPeriod::Annual => "paywall-buy-annual-loading",
                },
                14.0,
                rgb(button_text),
            )
        } else {
            Self::render_lucide_icon(LucideIcon::Zap, 14.0, rgb(button_text)).into_any_element()
        };
        let buy = self
            .workspace_toolbar_action_button(
                cta,
                Some(buy_icon),
                ToolbarButtonOptions {
                    button: ButtonOptions {
                        variant: ButtonVariant::Default,
                        size: ButtonSize::Default,
                        radius: ButtonRadius::Md,
                        disabled: busy,
                    },
                    loading: purchasing,
                    background: Some(rgb(accent)),
                    text_color: Some(rgb(button_text)),
                    hover_background: Some(rgb(button_hover)),
                    ..ToolbarButtonOptions::default()
                },
                cx.listener(move |this, _event, window, cx| {
                    this.purchase_offering(product_id.clone(), window, cx);
                    cx.stop_propagation();
                }),
            )
            .w_full();
        card.child(buy).into_any_element()
    }

    /// 额度包卡片行：每个额度包一张卡，与订阅卡同一套形态。
    ///
    /// 额度包没有计费周期，因此卡里不出现「每月 / 每年」这类单位；
    /// 它显示的是买到的额度与有效期——用户买的是额度，不是订阅。
    fn ai_pack_cards(
        &self,
        packs: &[&CatalogEntry],
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut row = div()
            .w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_stretch()
            .gap(px(20.0));
        for entry in packs {
            row = row.child(self.ai_pack_card(entry, busy, cx));
        }
        row.into_any_element()
    }

    /// 单张额度包卡：档位名、价格、买到多少额度、有效期、购买按钮。
    ///
    /// 形态复用订阅卡的骨架（卡片底、边框、整宽购买按钮），
    /// 差别在于没有周期、没有勾选权益列表：额度包的权益就是额度本身。
    fn ai_pack_card(
        &self,
        entry: &CatalogEntry,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // 额度包取饱和紫：月付是饱和蓝、年付是饱和绿，额度包必须与两者都不同，
        // 否则用户会把它当成第三个订阅档位，而不是另一条产品线。
        let accent = self.tokens.ui.saturated_violet;
        let button_text = self.tokens.ui.bg;
        let button_hover = self.tokens.ui.saturated_violet;
        // 额度包卡片可能不止一个渠道的报价，取第一个可购买的：
        // Apple 渠道下同一商品只会有一个可售报价。
        let offering = entry
            .offerings
            .iter()
            .find(|offering| !offering.display_price.is_empty());
        let Some(offering) = offering else {
            return div().into_any_element();
        };
        let product_id = offering.channel_product_id.clone();
        let cta = self
            .i18n
            .t("settings_view.account.ai_pack_cta")
            .replace("{{price}}", &offering.display_price);

        let mut card = div()
            .id(format!("paywall-ai-pack-{}", entry.product_key))
            .flex_1()
            .min_w(px(220.0))
            .rounded(px(self.tokens.radii.lg))
            .border_1()
            .border_color(rgb(self.tokens.ui.border))
            .bg(rgb(self.tokens.ui.bg_card))
            .p(px(21.0))
            .flex()
            .flex_col()
            .items_stretch()
            .gap(px(16.0));

        // 档位名：取商品定义的展示名，不取商品键。
        card = card.child(
            div()
                .w_full()
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(accent))
                .child(entry.title.clone()),
        );

        // 价格：与订阅卡一致的大字展示价。
        card = card.child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(28.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(self.tokens.ui.text_heading))
                        .child(offering.display_price.clone()),
                ),
        );

        // 买到多少额度、额度多久过期。
        // 额度金额只在 1:1 发放时给出（见 `ai_pack_shows_quota_amount`）：
        // 比例低于 1 的形态是订阅赠送额度那类，不在这里比价。
        let mut details = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0));
        if ai_pack_shows_quota_amount(entry.grant_ratio) {
            // 额度金额复用本地化价格：1:1 发放时两者数值相等，
            // 同一串价格既带币种符号又不会与价格对不上。
            let label = self
                .i18n
                .t("settings_view.account.ai_pack_quota")
                .replace("{{amount}}", &offering.display_price);
            details = details.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_shrink_0()
                            .mt(px(3.0))
                            .child(Self::render_lucide_icon(
                                LucideIcon::Check,
                                14.0,
                                rgb(accent),
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(self.tokens.metrics.ui_text_sm))
                            .text_color(rgb(self.tokens.ui.text))
                            .child(label),
                    ),
            );
        }
        if let Some(days) = entry.validity_days.filter(|days| *days > 0) {
            let label = self
                .i18n
                .t("settings_view.account.ai_pack_validity_days")
                .replace("{{days}}", &days.to_string());
            details = details.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_shrink_0()
                            .mt(px(3.0))
                            .child(Self::render_lucide_icon(
                                LucideIcon::Check,
                                14.0,
                                rgb(accent),
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(self.tokens.metrics.ui_text_sm))
                            .text_color(rgb(self.tokens.ui.text))
                            .child(label),
                    ),
            );
        }
        card = card.child(details);

        // 购买按钮：与订阅卡同一套按钮形态。
        let purchasing = self.payment.is_purchasing_channel(&offering.channel_product_id);
        let buy_icon = if purchasing {
            self.render_loading_icon(
                "paywall-buy-ai-pack-loading",
                14.0,
                rgb(button_text),
            )
        } else {
            Self::render_lucide_icon(LucideIcon::Zap, 14.0, rgb(button_text)).into_any_element()
        };
        let buy = self
            .workspace_toolbar_action_button(
                cta,
                Some(buy_icon),
                ToolbarButtonOptions {
                    button: ButtonOptions {
                        variant: ButtonVariant::Default,
                        size: ButtonSize::Default,
                        radius: ButtonRadius::Md,
                        disabled: busy,
                    },
                    loading: purchasing,
                    background: Some(rgb(accent)),
                    text_color: Some(rgb(button_text)),
                    hover_background: Some(rgb(button_hover)),
                    ..ToolbarButtonOptions::default()
                },
                cx.listener(move |this, _event, window, cx| {
                    this.purchase_offering(product_id.clone(), window, cx);
                    cx.stop_propagation();
                }),
            )
            .w_full();
        card.child(buy).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_one_to_one_pack_shows_the_quota_it_buys() {
        // 额度包是 1:1 发放：买到的额度与支付额相等，
        // 「含 ¥50.00 额度」告诉用户买到了什么，与价格一一对应。
        assert!(ai_pack_shows_quota_amount(Some(Decimal::ONE)));
    }

    #[test]
    fn a_pack_without_a_ratio_is_treated_as_one_to_one() {
        // 后端没给比例时按全额发放处理：额度包本身就是一次性充值包。
        assert!(ai_pack_shows_quota_amount(None));
    }

    #[test]
    fn a_discounted_pack_does_not_show_a_quota_amount() {
        // 比例低于 1 的形态是订阅赠送额度那类：金额一旦出现，用户会算出
        // 「付 $5 得 $2，亏了」。因此这类商品只显示价格与百分比。
        assert!(!ai_pack_shows_quota_amount(Some(
            Decimal::new(38, 2)
        )));
    }

    #[test]
    fn a_broken_ratio_does_not_show_a_quota_amount() {
        // 比例配错时宁可不显示：猜一个比例会给出错误的额度。
        assert!(!ai_pack_shows_quota_amount(Some(Decimal::ZERO)));
        assert!(!ai_pack_shows_quota_amount(Some(Decimal::NEGATIVE_ONE)));
    }

    #[test]
    fn a_ratio_with_trailing_zeros_is_still_one_to_one() {
        // 后端的 BigDecimal 带标度：1.0000 与 1.00 与 1 是同一个比例。
        // 用浮点比较会在这里出问题——按精度比较才能保证两者等价。
        assert!(ai_pack_shows_quota_amount(Some(Decimal::new(10_000, 4))));
        assert!(ai_pack_shows_quota_amount(Some(Decimal::new(100, 2))));
    }
}
