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
use crate::workspace::payment::{PaymentState, trim_decimal_for_display};
use crate::workspace::settings::controls::SETTINGS_ROW_LABEL_MIN_WIDTH;
use taim_member::BalanceAccountPayload;

/// 取不到值时的占位符。纯 ASCII 且无需翻译,故不进 11 语言包。
const ACCOUNT_VALUE_PLACEHOLDER: &str = "—";

/// "已复制"提示的停留时长。超过后 UI 自动回到 id 本身。
const ACCOUNT_COPY_HINT_DURATION: std::time::Duration = std::time::Duration::from_secs(2);

impl WorkspaceApp {
    pub(in crate::workspace) fn settings_account_section(
        &mut self,
        section_index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // 账号卡片(section 0)与余额卡片(section 1);越界索引直接落空,
        // 避免 `for` 循环里渲染尾部空元素。
        match section_index {
            0 => self.account_card(cx),
            1 => self.balance_card(cx),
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

    /// 余额卡片。各币种一行(可用余额 + 欠费提示),下面挂"充值"与
    /// "恢复购买"两个入口。
    ///
    /// 余额取数失败时**静默回落占位符**,与 email / Member ID 的既有约定一致:
    /// 账号页不因一次网络抖动弹错误通知。
    fn balance_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(AccountState::is_signed_in);
        let balances = &self.payment.balances;

        let mut rows: Vec<AnyElement> = Vec::new();
        if signed_in && balances.is_empty() {
            rows.push(self.balance_empty_row());
        } else if !balances.is_empty() {
            // 多个币种时给金额列一个表头：否则"10"是哪种币种的 10 说不清。
            rows.push(self.balance_label_row());
            for account in balances {
                rows.push(self.balance_currency_row(account));
            }
        }
        rows.push(self.balance_actions_row(signed_in, cx));
        if self.payment.purchase_panel_open {
            rows.push(self.balance_purchase_panel(cx));
        }

        self.settings_card("settings_view.account.balance_title", "", rows)
    }

    /// 无余额记录时的一行提示。
    fn balance_empty_row(&self) -> AnyElement {
        div()
            .w_full()
            .min_w(px(0.0))
            .text_size(px(self.tokens.metrics.ui_text_sm))
            .text_color(rgb(self.tokens.ui.text_muted))
            .child(
                self.i18n
                    .t("settings_view.account.balance_empty")
                    .to_string(),
            )
            .into_any_element()
    }

    /// 金额列的表头。
    fn balance_label_row(&self) -> AnyElement {
        div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(String::new()),
            )
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(
                        self.i18n
                            .t("settings_view.account.balance_available_label")
                            .to_string(),
                    ),
            )
            .into_any_element()
    }

    /// 一个币种的余额行:左侧币种,右侧可用余额;有欠费时补一行欠费提示。
    ///
    /// 欠费单独一行而不是并到金额后面:金额是后端算好的可用余额,
    /// 把欠费混进去会让用户对不上账。
    fn balance_currency_row(&self, account: &BalanceAccountPayload) -> AnyElement {
        let available = PaymentState::available_display(account);
        let row = div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .text_color(rgb(self.tokens.ui.text))
                    .child(account.currency.clone()),
            )
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(self.tokens.ui.text))
                    .child(available),
            );
        if !PaymentState::has_debt(account) {
            return row.into_any_element();
        }
        let debt_text = self
            .i18n
            .t("settings_view.account.balance_debt")
            .replace("{{amount}}", &trim_decimal_for_display(&account.debt_amount));
        div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(row)
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .text_color(rgb(0xef4444))
                    .child(debt_text),
            )
            .into_any_element()
    }

    /// "充值"与"恢复购买"两个按钮一行。
    ///
    /// 未登录时两者都不可用：没有会员身份就没有 `appAccountToken`，
    /// 购买会产生无归属的交易。
    fn balance_actions_row(&self, signed_in: bool, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.payment.operation.is_some();
        let disabled = !signed_in || busy;
        let top_up = self.help_outline_button_with_disabled(
            self.i18n.t("settings_view.account.top_up").to_string(),
            LucideIcon::Zap,
            disabled,
            |this, _, _, cx| this.open_payment_panel(cx),
            cx,
        );
        let restore = self.help_outline_button_with_disabled(
            self.i18n.t("settings_view.account.restore_purchases").to_string(),
            LucideIcon::RotateCcw,
            disabled,
            |this, _, _, cx| this.restore_purchases(cx),
            cx,
        );
        div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .child(top_up)
            .child(restore)
            .into_any_element()
    }

    /// 购买面板:列出当前渠道可购买的商品,每行一个"商品名 + 本地化价格 + 购买"。
    ///
    /// 面板内嵌在余额卡片里而不是弹窗:账号页是可滚动的虚拟列表,
    /// 弹窗会引入与既有两张卡片不同的交互形态。
    fn balance_purchase_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let products = self.payment.purchasable_products();
        if products.is_empty() {
            return div()
                .w_full()
                .min_w(px(0.0))
                .text_size(px(self.tokens.metrics.ui_text_sm))
                .text_color(rgb(self.tokens.ui.text_muted))
                .child(
                    self.i18n
                        .t("settings_view.account.top_up_unavailable")
                        .to_string(),
                )
                .into_any_element();
        }
        let busy = self.payment.operation.is_some();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (title, offering) in products {
            let product_id = offering.channel_product_id.clone();
            let price = offering.display_price.clone();
            let buy = self.help_outline_button_with_disabled(
                price.clone(),
                LucideIcon::Plus,
                busy,
                move |this, _, _, cx| this.purchase_offering(product_id.clone(), cx),
                cx,
            );
            rows.push(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(self.tokens.metrics.settings_row_gap))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .text_size(px(self.tokens.metrics.ui_text_sm))
                            .text_color(rgb(self.tokens.ui.text))
                            .child(title),
                    )
                    .child(buy)
                    .into_any_element(),
            );
        }
        div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .children(rows)
            .into_any_element()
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
        let member = self.account.as_ref().and_then(AccountState::member_info);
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
            .child(self.account_member_rows(member, cx))
            .into_any_element()
    }

    /// Email 与 Member ID 两行。两行都排在"登录方式 + 登出"下方;
    /// 未取到数据、或取数失败时渲染 `—` 占位,不弹错误通知。
    ///
    /// Member ID 整行可点击复制,复制的目标是纯数字 id,不涉及 token。
    fn account_member_rows(
        &self,
        member: Option<taim_member::AccountInfoPayload>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (email, id) = account_member_display_values(member.as_ref());

        div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .child(self.account_member_row(
                "settings_view.account.member_email_label",
                email,
                false,
                cx,
            ))
            .child(self.account_member_row(
                "settings_view.account.member_id_label",
                id,
                true,
                cx,
            ))
            .into_any_element()
    }

    /// 单条 `标签: 值` 行。`copyable` 为真时整行响应点击并切换到"已复制"文案;
    /// 占位值不可复制,避免把 `—` 写进剪贴板。
    fn account_member_row(
        &self,
        label_key: &str,
        value: String,
        copyable: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_placeholder = value == ACCOUNT_VALUE_PLACEHOLDER;
        let copied = copyable
            && !is_placeholder
            && self.account_id_copied_at.is_some_and(|at| at.elapsed() < ACCOUNT_COPY_HINT_DURATION);
        let value_text = if copied {
            self.i18n.t("settings_view.account.copy_id_hint").to_string()
        } else {
            value.clone()
        };
        let color = if is_placeholder {
            self.tokens.ui.text_muted
        } else {
            self.tokens.ui.text
        };
        let row = div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .child(
                div()
                    .flex_none()
                    .min_w(px(SETTINGS_ROW_LABEL_MIN_WIDTH))
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .text_color(rgb(self.tokens.ui.text))
                    .child(self.i18n.t(label_key).to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .text_color(rgb(color))
                    .child(value_text),
            );
        if copyable && !is_placeholder {
            // 整行即复制热区:指针光标加上短暂"已复制"提示,构成唯一入口,
            // 不再叠加常驻按钮,避免同一个动作有两个可点区域。
            row.id(format!("account-copy-member-id-{value}"))
                .cursor(gpui::CursorStyle::PointingHand)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _event, _window, cx| {
                        this.copy_account_member_id(value.clone(), cx);
                    }),
                )
                .into_any_element()
        } else {
            row.into_any_element()
        }
    }

    /// 把 Member ID 写入系统剪贴板,并置上"已复制"提示的时间戳。
    /// 只接受后端返回的数字 id —— 占位符与任何非 id 内容都不进剪贴板。
    fn copy_account_member_id(&mut self, id: String, cx: &mut Context<Self>) {
        self.account_id_copied_at = Some(std::time::Instant::now());
        cx.write_to_clipboard(ClipboardItem::new_string(id));
        cx.notify();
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
        // 取消在途身份拉取:响应回来后不能重新写回上一个账号的邮箱。
        // 任务内的登录态复查是第二道保险,取消本身才是第一道。
        self.member_fetch_task = None;
        // 身份已在 `account.clear()` 里丢弃;复制提示同理,
        // 否则登出后的空态仍会挂着上一次账号的"已复制"。
        self.account_id_copied_at = None;
        // 交易监听与余额状态一并清掉:监听带着上一个账号的认证头继续跑
        // 会持续 401,余额也不能跨账号残留。
        self.stop_payment_listener();
        cx.notify();
    }
}

/// 把拉到的身份映射成两行要显示的文案。
///
/// 三种"没有值"的情况都归一到占位符,调用方无需区分:取数尚未落地、
/// 取数失败(约定静默回落)、以及后端对未产出地址的渠道返回空串
/// —— 后者是 Apple 建号时的真实形态,不是异常。
fn account_member_display_values(
    member: Option<&taim_member::AccountInfoPayload>,
) -> (String, String) {
    let email = member
        .map(|payload| payload.email.as_str())
        .filter(|email| !email.is_empty())
        .unwrap_or(ACCOUNT_VALUE_PLACEHOLDER);
    let id = member
        .map(|payload| payload.id.to_string())
        .unwrap_or_else(|| ACCOUNT_VALUE_PLACEHOLDER.to_string());
    (email.to_string(), id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use taim_member::AccountInfoPayload;

    #[test]
    fn a_fetched_member_shows_email_and_id_verbatim() {
        let member = AccountInfoPayload {
            id: 42,
            email: "demo@example.com".into(),
        };
        assert_eq!(
            account_member_display_values(Some(&member)),
            ("demo@example.com".to_string(), "42".to_string()),
        );
    }

    #[test]
    fn a_failed_fetch_falls_back_to_the_placeholder_for_both_rows() {
        // 网络 / 401 / 解析错在 UI 上不可区分,必须一致回落,
        // 且 email 与 id 两行不能一个显示占位、一个显示残值。
        let (email, id) = account_member_display_values(None);
        assert_eq!(email, ACCOUNT_VALUE_PLACEHOLDER);
        assert_eq!(id, ACCOUNT_VALUE_PLACEHOLDER);
    }

    #[test]
    fn an_empty_email_from_the_backend_is_not_rendered_as_a_blank_row() {
        // Apple 建号拿不到地址时后端返回空串。这不是异常,但空行会让用户
        // 以为程序坏了,必须与"取数失败"一样显示占位符。
        let member = AccountInfoPayload {
            id: 7,
            email: String::new(),
        };
        let (email, id) = account_member_display_values(Some(&member));
        assert_eq!(email, ACCOUNT_VALUE_PLACEHOLDER, "空 email 必须回落占位符");
        assert_eq!(id, "7", "同一次取数里 id 仍应正常显示");
    }
}
