// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 订阅弹窗：月付 / 年付双卡并排。
//!
//! 形态对齐 Termius 式宽弹窗：标题 + 两张价格卡横排，
//! 每张卡自带档位名、价格、权益与购买按钮，整卡可点切换周期。
//! 自动续订说明与条款链接不渲染：Apple 系统购买面板已明示，
//! 弹窗内重复只会挤占价格与权益的空间。
//! 弹窗是工作区级入口，由 `payment.subscription_dialog_open` 驱动挂载。

use super::*;
use taim_pay::catalog::BillingPeriod;

// 宽弹窗：双卡并排需要横向空间；高度随内容自适应，不再锁死纵向尺寸。
pub(in crate::workspace) const SUBSCRIPTION_PAYWALL_WIDTH: f32 = 760.0;
// 大圆角：覆盖 `dialog_content` 默认的中圆角，与卡片形成两级圆角层次。
pub(in crate::workspace) const SUBSCRIPTION_PAYWALL_RADIUS: f32 = 18.0;

impl WorkspaceApp {
    pub(in crate::workspace) fn render_subscription_paywall_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.payment.selected_subscription_period;
        let monthly = self.payment.subscription_offering_for(BillingPeriod::Monthly);
        let annual = self.payment.subscription_offering_for(BillingPeriod::Annual);
        let discount = self.payment.annual_discount_percent();
        let busy = self.payment.operation.is_some();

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
                .child(self.subscription_paywall_header(cx))
                .child(self.subscription_paywall_body(
                    selected,
                    monthly.as_ref(),
                    annual.as_ref(),
                    discount,
                    busy,
                    cx,
                )),
        );
        backdrop.child(form).into_any_element()
    }

    /// 标题行：标题放大一级，与副文案拉开层次。
    ///
    /// 外壳用了大圆角，顶部的 `dialog_header` 也要跟随放大，
    /// 否则面板底色会从直角缝里露出来。
    fn subscription_paywall_header(&self, cx: &mut Context<Self>) -> AnyElement {
        dialog_header(&self.tokens)
            .rounded_t(px(rounded_shell_child_radius(
                SUBSCRIPTION_PAYWALL_RADIUS,
            )))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        dialog_title(
                            &self.tokens,
                            self.i18n.t("settings_view.account.subscription_title"),
                        )
                        .text_size(px(20.0)),
                    )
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
            .child(dialog_description(
                &self.tokens,
                self.i18n.t("settings_view.account.subscription_subtitle"),
            ))
            .into_any_element()
    }

    /// 双卡横排主体：卡内自带购买按钮，底部只保留恢复购买。
    fn subscription_paywall_body(
        &self,
        selected: BillingPeriod,
        monthly: Option<&(String, &taim_pay::catalog::Offering)>,
        annual: Option<&(String, &taim_pay::catalog::Offering)>,
        discount: Option<u32>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut body = oxideterm_gpui_ui::modal::modal_body(&self.tokens)
            .id("subscription-paywall-scroll")
            .flex_1()
            .min_h(px(0.0))
            .selectable_overflow_y_scrollbar(
                &self.selectable_text_scroll_handle("subscription-paywall-scroll"),
            )
            .bg(rgb(self.tokens.ui.bg_elevated));
        if monthly.is_none() && annual.is_none() {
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
            let mut row = div()
                .w_full()
                .flex()
                .flex_row()
                .items_stretch()
                .gap(px(12.0));
            if let Some(offering) = monthly {
                row = row.child(self.subscription_plan_card(
                    BillingPeriod::Monthly,
                    offering,
                    None,
                    selected,
                    busy,
                    cx,
                ));
            }
            if let Some(offering) = annual {
                row = row.child(self.subscription_plan_card(
                    BillingPeriod::Annual,
                    offering,
                    discount,
                    selected,
                    busy,
                    cx,
                ));
            }
            body = body.child(row);
            body = body.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .child(self.help_outline_button_with_disabled(
                        self.i18n.t("settings_view.account.restore_purchases").to_string(),
                        LucideIcon::RotateCcw,
                        busy,
                        |this, _, _, cx| this.restore_purchases(cx),
                        cx,
                    )),
            );
        }
        body.into_any_element()
    }

    /// 单张价格卡：档位名、价格、权益、购买按钮，整卡可点切换周期。
    ///
    /// 月付取强调色、年付取成功色：勾选图标、档位名与购买按钮用同一颜色，
    /// 卡内视觉统一；选中态用同色边框高亮，未选中 hover 只换边框。
    fn subscription_plan_card(
        &self,
        period: BillingPeriod,
        offering: &(String, &taim_pay::catalog::Offering),
        discount: Option<u32>,
        selected_period: BillingPeriod,
        busy: bool,
        cx: &mut Context<Self>
    ) -> AnyElement {
        let selected = selected_period == period;
        // 卡内统一色：月付强调色，年付成功色（推荐档），按钮文字随底色走对应前景。
        let (accent, button_text, button_hover) = match period {
            BillingPeriod::Monthly => (
                self.tokens.ui.accent,
                self.tokens.ui.accent_text,
                self.tokens.ui.accent_hover,
            ),
            BillingPeriod::Annual => (
                self.tokens.ui.success,
                self.tokens.ui.bg,
                self.tokens.ui.success,
            ),
        };
        let hover_bg = self.tokens.ui.bg_hover;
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

        let mut card = div()
            .flex_1()
            .min_w(px(0.0))
            .rounded(px(self.tokens.radii.lg))
            .border_1()
            .border_color(rgb(if selected {
                accent
            } else {
                self.tokens.ui.border
            }))
            .bg(rgb(self.tokens.ui.bg_panel))
            .p(px(16.0))
            .flex()
            .flex_col()
            .items_stretch()
            .gap(px(12.0))
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(hover_bg)).border_color(rgb(accent)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event, _window, cx| {
                    this.select_subscription_period(period, cx);
                    cx.stop_propagation();
                }),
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
            title_row = title_row.child(self.text_badge(label, self.tokens.ui.success));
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

        // 权益：勾选图标与档位同色。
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
        for feature_key in [
            "settings_view.account.subscription_feature_1",
            "settings_view.account.subscription_feature_2",
            "settings_view.account.subscription_feature_3",
            "settings_view.account.subscription_feature_4",
        ] {
            features = features.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(Self::render_lucide_icon(
                        LucideIcon::CheckCircle,
                        14.0,
                        rgb(accent),
                    ))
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

        // 购买按钮：与卡内统一色，整宽实心。
        let buy = self
            .workspace_toolbar_action_button(
                cta,
                Some(
                    Self::render_lucide_icon(LucideIcon::Zap, 14.0, rgb(button_text))
                        .into_any_element(),
                ),
                ToolbarButtonOptions {
                    button: ButtonOptions {
                        variant: ButtonVariant::Default,
                        size: ButtonSize::Default,
                        radius: ButtonRadius::Md,
                        disabled: busy,
                    },
                    background: Some(rgb(accent)),
                    text_color: Some(rgb(button_text)),
                    hover_background: Some(rgb(button_hover)),
                    ..ToolbarButtonOptions::default()
                },
                cx.listener(move |this, _event, _window, cx| {
                    this.select_subscription_period(period, cx);
                    this.purchase_offering(product_id.clone(), cx);
                    cx.stop_propagation();
                }),
            )
            .w_full();
        card.child(buy).into_any_element()
    }
}
