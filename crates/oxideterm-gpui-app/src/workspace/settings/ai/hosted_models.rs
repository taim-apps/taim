use super::*;

use oxideterm_gpui_ai::state::backend_catalog::AiBackendCatalogFailure;

/// 托管模型分组卡片。
///
/// 托管目录由后端给定，客户端不提供增删改：这里只读展示平台与模型，
/// 让用户知道哪些模型走 Taim 云端计费、哪些走自管 provider 直接计费。
impl WorkspaceApp {
    pub(in crate::workspace) fn ai_hosted_models_section(
        &self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let catalog = self.ai.state.read(cx).backend_catalog().cloned();
        let loading = self.ai.state.read(cx).backend_catalog_is_loading();
        let failure = self.ai.state.read(cx).backend_catalog_failure();

        let mut body = div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(12.0));

        if loading {
            body = body.child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(self.i18n.t("settings_view.ai.cloud_catalog_loading")),
            );
        }

        if let Some(failure) = failure {
            // 目录端点已免登录：失败只有网络失败与后端业务失败两档，
            // 失败态只给刷新出口，不引导登录。
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .rounded(px(self.tokens.radii.md))
                    .border_1()
                    .border_color(rgba((self.tokens.ui.warning << 8) | 0x4d))
                    .bg(rgba((self.tokens.ui.warning << 8) | 0x1a))
                    .px(px(12.0))
                    .py(px(8.0))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_size(px(self.tokens.metrics.ui_text_sm))
                            .text_color(rgb(self.tokens.ui.text))
                            .child(match failure {
                                AiBackendCatalogFailure::Unavailable => {
                                    self.i18n.t("settings_view.ai.cloud_catalog_unavailable")
                                }
                                AiBackendCatalogFailure::Backend(label) => self.i18n.t(label),
                            }),
                    )
                    .child(
                        div()
                            .flex_none()
                            .rounded(px(self.tokens.radii.md))
                            .border_1()
                            .border_color(rgb(self.tokens.ui.border))
                            .px(px(12.0))
                            .py(px(6.0))
                            .text_size(px(self.tokens.metrics.ui_text_sm))
                            .text_color(rgb(self.tokens.ui.text))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(self.tokens.ui.bg_hover)))
                            .child(self.i18n.t("settings_view.ai.cloud_catalog_refresh"))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _event, _window, cx| {
                                    this.reload_ai_backend_catalog(cx);
                                    cx.stop_propagation();
                                }),
                            ),
                    ),
            );
        }

        if let Some(catalog) = catalog {
            let groups = catalog.platform_groups();
            if groups.is_empty() {
                body = body.child(
                    div()
                        .text_size(px(self.tokens.metrics.ui_text_sm))
                        .text_color(rgb(self.tokens.ui.text_muted))
                        .child(self.i18n.t("settings_view.ai.cloud_catalog_empty")),
                );
            }
            for group in groups {
                body = body.child(self.ai_hosted_model_platform_group(&group));
            }
        }

        body = body.child(
            div()
                .text_size(px(self.tokens.metrics.ui_text_xs))
                .text_color(rgb(self.tokens.ui.text_muted))
                .child(self.i18n.t("settings_view.ai.self_hosted_provider_notice")),
        );

        let card = div()
            .w_full()
            .min_w(px(0.0))
            .rounded(px(self.tokens.radii.lg))
            .border_1()
            .border_color(rgb(self.tokens.ui.border))
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(self.tokens.ui.text))
                    .child(self.i18n.t("settings_view.ai.hosted_models").to_uppercase()),
            )
            .child(body);
        self.settings_card_surface(card, self.tokens.ui.bg_card)
            .into_any_element()
    }

    fn ai_hosted_model_platform_group(
        &self,
        group: &cloud_ai::BackendPlatformGroup,
    ) -> AnyElement {
        let mut group_body = div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(group.platform.clone()),
            );
        for entry in &group.entries {
            group_body = group_body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .rounded(px(self.tokens.radii.sm))
                    .px(px(8.0))
                    .py(px(6.0))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_size(px(self.tokens.metrics.ui_text_sm))
                            .text_color(rgb(self.tokens.ui.text))
                            .child(entry.taim_display_name.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(self.tokens.metrics.ui_text_xs))
                            .text_color(rgb(self.tokens.ui.text_muted))
                            .child(entry.id.clone()),
                    ),
            );
        }
        group_body.into_any_element()
    }
}
