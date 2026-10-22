// Settings → Account 页面(MVP)。形态严格对齐 `帐号页/Account-MVP.md` §3:
//
// - 唯一一张卡片;不展示 email / Member ID / 显示名 / 手机号
// - 已登录态:`sign_in_with_apple` 标签 + `signed_in` 徽标 + `logout` 按钮 + `session_restore_hint` 副文案
// - 未登录态:`sign_in_with_apple` 按钮(触发 `begin_taim_member_sign_in`)+ `signed_out` 徽标
// - 登录中:按钮置灰 + 文本切换到 `signing_in`(URL 状态由 `signin_task` 单源决定)
// - 错误回退:不弹本卡内模态,复用既有的 `SignInOutcome` 通知中心(§5 硬约束 S-3 / §8)
//
// 状态读取:登录态来自 `AccountState::is_signed_in()`,单一真相源;
// 这里不再发起任何 `fetch_account_info` 类的网络请求 —— v1.1 扩展
// (email / Member ID) 见文档 §10.3,落地时再加。

use super::*;
use crate::workspace::member::AccountState;

impl WorkspaceApp {
    pub(in crate::workspace) fn settings_account_section(
        &mut self,
        section_index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // 只有一张卡片(section 0);越界索引直接落空,避免 `for` 循环里渲染尾部空元素。
        match section_index {
            0 => self.account_card(cx),
            _ => div().into_any_element(),
        }
    }

    /// 单卡片主体。三种状态(已登录 / 未登录 / 配置缺失)共用同一外壳,
    /// 内部用左右两半的左半表达"操作"、右半表达"状态徽标",
    /// 而不是把卡面切成两卡 —— 这是 spec §3 卡式分区的本意。
    fn account_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let configured = self.account.is_some();
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(AccountState::is_signed_in);
        // `signin_task` 仍在跑时,登录按钮置灰(与 §3.2"加载中…禁用"对齐);
        // 登出按钮不受该标志影响——MVP 不做登出确认,见 §3.3 取舍表。
        let sign_in_busy = self.signin_task.is_some();

        let action = if !configured {
            // 配置缺失(spec §3.3):给一段静态文案,不渲染任何按钮,
            // 避免用户点下去发现根本没有 Apple sheet 可谈。
            self.account_unavailable_placeholder()
        } else if signed_in {
            self.account_signed_in_actions(cx)
        } else {
            self.account_signed_out_action(sign_in_busy, cx)
        };

        let status_badge = self.account_status_badge(signed_in);
        let hint = self
            .i18n
            .t("settings_view.account.session_restore_hint")
            .to_string();

        self.settings_card(
            "settings_view.account.section_title",
            "",
            vec![
                self.account_action_row(action, status_badge),
                self.account_hint_row(hint),
            ],
        )
    }

    /// 左操作 + 右状态徽标 一行。复用 `setting_row` 的左 flex / 右控件布局,
    /// 把徽标当成"右侧控件"传入,避免再写一条 `account_info_row`。
    fn account_action_row(&self, action: AnyElement, badge: AnyElement) -> AnyElement {
        div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .child(action)
            .child(badge)
            .into_any_element()
    }

    /// spec §3.1 副文案独立成行,在卡内与主行隔开。这一段不属于标题区,
    /// 而是承载"会话在退出 App 后自动恢复"的承诺。
    fn account_hint_row(&self, hint: String) -> AnyElement {
        div()
            .w_full()
            .min_w(px(0.0))
            .text_size(px(self.tokens.metrics.ui_text_xs))
            .text_color(rgb(self.tokens.ui.text_muted))
            .child(hint)
            .into_any_element()
    }

    /// 已登录态:左侧"Sign in with Apple"标签(spec §3.1 表示这是登录方式的告知),
    /// 右侧登出按钮(spec §3.1 行尾 `Log out`)。
    fn account_signed_in_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(self.tokens.ui.text))
                    .child(
                        self.i18n
                            .t("settings_view.account.sign_in_with_apple")
                            .to_string(),
                    ),
            )
            .child(self.help_outline_button_with_disabled(
                self.i18n.t("settings_view.account.logout").to_string(),
                LucideIcon::Power,
                false,
                |this, _, _, cx| this.account_sign_out(cx),
                cx,
            ))
            .into_any_element()
    }

    /// 未登录态:左侧就是登录按钮本身(spec §3.2),由 `help_outline_button_with_disabled`
    /// 提供禁用态与加载中样式钩子。`sign_in_busy=true` 时按钮置灰 + 文案切换
    /// 到 `signing_in` —— 与 §3.2"Signing in…并禁用"的验收条目对齐。
    fn account_signed_out_action(&self, sign_in_busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let (label_key, icon) = if sign_in_busy {
            ("settings_view.account.signing_in", LucideIcon::LoaderCircle)
        } else {
            (
                "settings_view.account.sign_in_with_apple",
                LucideIcon::KeyRound,
            )
        };
        // 单独包一层 div 把按钮左对齐 —— `help_outline_button_with_disabled` 返回的是
        // 自带 wrapper 的 button,这里仍要受到外层 flex row 的控制。
        div()
            .child(self.help_outline_button_with_disabled(
                self.i18n.t(label_key).to_string(),
                icon,
                sign_in_busy,
                |this, _, _, cx| this.begin_taim_member_sign_in(cx),
                cx,
            ))
            .into_any_element()
    }

    /// 状态徽标。`signed_in` 走 `signed_in` 键,否则走 `signed_out`;两者都复用
    /// 同一个 `text_badge`,只换文案与色调(spec §3.1 / §3.2 的徽标)。
    fn account_status_badge(&self, signed_in: bool) -> AnyElement {
        let (key, color) = if signed_in {
            ("settings_view.account.signed_in", 0x22c55e)
        } else {
            ("settings_view.account.signed_out", self.tokens.ui.text_muted)
        };
        self.text_badge(self.i18n.t(key).to_string(), color)
    }

    /// 配置缺失(spec §3.3 取舍)的占位。这里不渲染按钮,
    /// 给一行"—"提示用户本卡目前不可交互。
    fn account_unavailable_placeholder(&self) -> AnyElement {
        // spec 没有为这种状态定 i18n key;用现有的 `signed_out` 文案复用,
        // 语义接近"现在不展示可用会话"。避免另开键位的 11 包同步工作。
        div()
            .text_size(px(self.tokens.metrics.ui_text_sm))
            .text_color(rgb(self.tokens.ui.text_muted))
            .child(
                self.i18n
                    .t("settings_view.account.signed_out")
                    .to_string(),
            )
            .into_any_element()
    }

    /// 退出登录:清 session、清 token-store、关闭登录面板在途任务。MVP 不做
    /// 确认 dialog(spec §3.3),点击即生效。
    fn account_sign_out(&mut self, cx: &mut Context<Self>) {
        if let Some(account) = self.account.as_mut() {
            account.clear();
        }
        // 在途登录也清掉:它已经完成流程的话,后续不会触发回归;
        // 未完成的话,等 `begin_taim_member_sign_in` 的 `cx.spawn` 走完后,
        // 仍会回到 `push_signin_outcome`,用户在通知中心看到失败即可。
        self.signin_task = None;
        cx.notify();
    }
}
