// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

use gpui::{AnyElement, FontWeight, Styled, div, prelude::*, px, rgb};

use crate::{OnboardingFrame, OnboardingLaunchActions, OnboardingViewBindings};
use super::launch::render_launch_step;

pub(crate) fn render_overview_step(
    frame: &OnboardingFrame,
    bindings: &OnboardingViewBindings,
    actions: OnboardingLaunchActions,
    wide: bool,
) -> AnyElement {
    div()
        .id("onboarding-overview-page")
        .debug_selector(|| "onboarding-overview-page".into())
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(
            div()
                .text_size(px(frame.tokens.metrics.welcome_wordmark_font_size))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(frame.tokens.ui.text_heading))
                .child("Taim"),
        )
        .child(
            div()
                .text_size(px(frame.tokens.metrics.ui_text_sm))
                .text_color(rgb(frame.tokens.ui.text_muted))
                .child(frame.i18n.t("onboarding.subtitle")),
        )
        .child(render_launch_step(frame, bindings, actions, wide))
        .into_any_element()
}
