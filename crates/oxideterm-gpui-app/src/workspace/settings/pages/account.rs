// Settings → Account 页面。形态严格对齐 `taim-doc/帐号页/Account-MVP.md` §3:
//
// - 两张卡片:账号卡 + 余额卡;余额卡形态见该文档引用的支付文档
// - 已登录态:`sign_in_with_apple` 标签 + `signed_in` 徽标(顶行)+ email / Member ID 行
//   + `session_restore_hint` 副文案 + `logout` 按钮(独占末行)
// - 未登录态:`sign_in_with_apple` 按钮(触发 `begin_taim_member_sign_in`)+ `signed_out` 徽标
// - 登录中:按钮置灰 + 文本切换到 `signing_in`(URL 状态由 `signin_task` 单源决定)
// - 错误回退:不弹本卡内模态,复用既有的 `SignInOutcome` 通知中心(§5 硬约束 S-3 / §8)
//
// 状态读取:登录态来自 `AccountState::is_signed_in()`,单一真相源;
// 这里不再发起任何 `fetch_account_info` 类的网络请求 —— 取数由
// `workspace/member.rs` 的 `refresh_account_member` 在进入页签与登录成功后触发。

use super::*;
use crate::workspace::member::AccountState;
use crate::workspace::payment::{PaymentState, trim_decimal_for_display};
use crate::workspace::settings::controls::SETTINGS_ROW_LABEL_MIN_WIDTH;
use crate::workspace::vault_gate::{VaultDialog, VaultGateStage};
use taim_member::BalanceAccountPayload;

/// 取不到值时的占位符。纯 ASCII 且无需翻译,故不进 11 语言包。
const ACCOUNT_VALUE_PLACEHOLDER: &str = "—";

/// 余额卡右侧金额列的最小宽度。表头与各币种行共用同一宽度,
/// 右对齐后金额纵向对齐;窄窗口下金额列按内容收缩,不会挤出卡片。
const BALANCE_AMOUNT_COLUMN_MIN_WIDTH: f32 = 96.0;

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
            2 => self.vault_card(cx),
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
            self.account_signed_in_label()
        } else {
            self.account_signed_out_action(sign_in_busy, cx)
        };

        // 副文案:承载"会话在退出 App 后自动恢复"的承诺,排在身份行之下。
        let hint = self
            .i18n
            .t("settings_view.account.session_restore_hint")
            .to_string();

        // Email / Member ID 独立成行,排在"登录方式 + 徽标"下方。
        // 它们不能作为 `account_action_row` 里徽标的同行兄弟:那行的横向布局
        // 会把 `w_full` 的纵向容器按父容器 100% 计算宽度,叠加左侧控件
        // 后撑破卡片。
        let member_rows = if signed_in {
            let member = self.account.as_ref().and_then(AccountState::member_info);
            Some(self.account_member_rows(member, cx))
        } else {
            None
        };

        // 登出按钮只在已登录态存在;它在哪一行由 `account_card_rows` 决定。
        let logout_button = if signed_in {
            Some(self.account_logout_button(cx))
        } else {
            None
        };

        let rows = account_card_rows(
            self.tokens.metrics.settings_row_gap,
            action,
            self.account_status_badge(signed_in),
            member_rows,
            self.account_hint_row(hint),
            logout_button,
        );

        self.settings_card("settings_view.account.section_title", "", rows)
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

        self.settings_card("settings_view.account.balance_title", "", rows)
    }

    /// 端到端加密卡片。
    ///
    /// 三个入口对应三个不同的服务端状态，形态由服务端状态决定而不是由用户
    /// 记忆决定（见 `taim-doc/鉴权和用户数据加密/端到端加密/design.md` §4.13）：
    ///
    /// - 未启用（服务端没有凭据行）：给「设置加密口令」入口；
    /// - 已启用但本机未解锁（钥匙串没有数据密钥）：给「解锁」入口；
    /// - 已启用且已解锁：给「修改加密口令」入口与云同步开关。
    ///
    /// 未登录时整段不渲染：没有账号就没有保险箱，「启用 E2EE」这个概念
    /// 也不成立。
    fn vault_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(AccountState::is_signed_in);
        if !signed_in {
            // 未登录不渲染整段，而不是渲染成灰的：灰着的入口会让人以为
            // 登录后就能用，而实际上登录只是前提之一。
            return div().into_any_element();
        }
        // 服务端状态还没查到时不做任何判断：此刻显示「未启用」会让用户
        // 以为自己的保险箱不存在。
        let Some(status) = self.vault_gate.status else {
            return self.settings_card(
                "settings_view.account.vault_section_title",
                "",
                vec![self.vault_status_row(
                    "settings_view.account.vault_checking",
                    None,
                )],
            );
        };

        let enabled = matches!(status, e2ee_vault::VaultStatus::Initialized);
        let unlocked = self.vault_gate.stage == VaultGateStage::Unlocked;

        // 徽标只在「已启用」时给：未启用时左侧标签已经写着「端到端加密未启用」，
        // 再挂一个「已启用」徽标是自相矛盾的两句话。
        let mut rows = vec![self.vault_status_row(
            if enabled {
                "settings_view.account.vault_enabled_label"
            } else {
                "settings_view.account.vault_not_enabled_label"
            },
            enabled.then(|| {
                if unlocked {
                    self.tokens.ui.success
                } else {
                    self.tokens.ui.text_muted
                }
            }),
        )];
        rows.push(self.vault_description_row());

        if !enabled {
            rows.push(self.vault_action_row(
                "settings_view.account.vault_set_password",
                VaultDialog::Setup,
                cx,
            ));
        } else if unlocked {
            rows.push(self.vault_action_row(
                "settings_view.account.vault_change_password",
                VaultDialog::ChangePassword,
                cx,
            ));
            // 云同步开关只在已启用时可用：没启用 E2EE 就没有可同步的记录，
            // 这个开关也没有意义。
            rows.push(self.vault_cloud_sync_row(cx));
        } else {
            rows.push(self.vault_action_row(
                "settings_view.account.vault_unlock",
                VaultDialog::Unlock,
                cx,
            ));
        }

        self.settings_card("settings_view.account.vault_section_title", "", rows)
    }

    /// 端到端加密的状态行：左侧标签，右侧状态徽标。
    ///
    /// 与账号卡的状态徽标同一形态：徽标是状态指示，不与操作入口同行。
    ///
    /// `color` 为 `None` 时不挂徽标：徽标文字恒为「已启用」，没有徽标可挂
    /// 的状态（未启用、未查到）不能借用这句话。
    fn vault_status_row(&self, label_key: &str, color: Option<u32>) -> AnyElement {
        let label = div()
            .flex_none()
            .max_w_full()
            .truncate()
            .text_size(px(self.tokens.metrics.ui_text_sm))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(rgb(self.tokens.ui.text))
            .child(self.i18n.t(label_key).to_string())
            .into_any_element();
        let trailing = color.map(|color| {
            div()
                .flex_none()
                .child(self.text_badge(
                    self.i18n.t("settings_view.account.vault_status_badge").to_string(),
                    color,
                ))
                .into_any_element()
        });
        account_action_row_layout(
            self.tokens.metrics.settings_row_gap,
            label,
            trailing.into_iter().collect(),
        )
    }

    /// 端到端加密的说明行。
    ///
    /// 说明文字单独一行而不是塞进标题：标题是「端到端加密」，说明要讲的是
    /// 「口令无法找回」这类用户必须先知道的事。
    fn vault_description_row(&self) -> AnyElement {
        div()
            .w_full()
            .min_w(px(0.0))
            .text_size(px(self.tokens.metrics.ui_text_xs))
            .text_color(rgb(self.tokens.ui.text_muted))
            .child(
                self.i18n
                    .t("settings_view.account.vault_set_password_description")
                    .to_string(),
            )
            .into_any_element()
    }

    /// 端到端加密的操作按钮行。
    ///
    /// 破坏性/成组入口靠左、内容宽，与余额卡的「充值」同一形态。
    fn vault_action_row(
        &self,
        label_key: &str,
        dialog: VaultDialog,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button = self.help_outline_button_with_disabled(
            self.i18n.t(label_key).to_string(),
            LucideIcon::Lock,
            self.vault_gate.pending,
            move |this, _event, _window, cx| {
                this.open_vault_dialog(dialog, cx);
                cx.stop_propagation();
            },
            cx,
        );
        div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .child(div().flex_none().child(button))
            .into_any_element()
    }

    /// 云同步开关行。
    ///
    /// 开关与「启用 E2EE」是两个正交的选择：启用 E2EE 只保护本地数据，
    /// 勾上这个开关才把数据上云。见 `design.md` §4.13。
    fn vault_cloud_sync_row(&self, cx: &mut Context<Self>) -> AnyElement {
        self.setting_row(
            "settings_view.account.vault_cloud_sync_label",
            "settings_view.account.vault_cloud_sync_hint",
            checkbox(
                &self.tokens,
                "settings_view.account.vault_cloud_sync_label".to_owned(),
                String::new(),
                self.vault_cloud_sync_enabled(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, _window, cx| {
                    this.toggle_vault_cloud_sync(cx);
                    cx.stop_propagation();
                }),
            )
            .into_any_element(),
            cx,
        )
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
                    .flex_1()
                    .min_w(px(0.0))
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(String::new()),
            )
            .child(
                div()
                    .flex_none()
                    .min_w(px(BALANCE_AMOUNT_COLUMN_MIN_WIDTH))
                    .text_align(gpui::TextAlign::Right)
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
        let row = balance_value_row_layout(
            self.tokens.metrics.settings_row_gap,
            self.tokens.metrics.ui_text_sm,
            account.currency.clone(),
            available,
            self.tokens.ui.text,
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
            .flex_wrap()
            .items_center()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .child(div().flex_none().child(top_up))
            .child(div().flex_none().child(restore))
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

    /// 已登录态的登录方式标签(spec §3.1 表示这是登录方式的告知)。
    ///
    /// 只是一段文字,不随左列拉伸:宽度足够时它贴着内容宽度显示,不会因为
    /// 弹性增长把右侧的状态徽标推到很远。
    ///
    /// Email / Member ID 不在这里:它们各自占一整行,排在本行下方
    /// (见 `account_card`)。塞进同一横向行会让这几段宽度叠加后溢出卡片。
    fn account_signed_in_label(&self) -> AnyElement {
        div()
            .flex_none()
            .max_w_full()
            .truncate()
            .text_size(px(self.tokens.metrics.ui_text_sm))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(rgb(self.tokens.ui.text))
            .child(
                self.i18n
                    .t("settings_view.account.sign_in_with_apple")
                    .to_string(),
            )
            .into_any_element()
    }

    /// 已登录态的登出按钮。
    ///
    /// 独占卡片末行,不进入 `account_action_row` 的行尾控件组。
    fn account_logout_button(&self, cx: &mut Context<Self>) -> AnyElement {
        self.help_outline_button_with_disabled(
            self.i18n.t("settings_view.account.logout").to_string(),
            LucideIcon::Power,
            false,
            |this, _, _, cx| this.request_sign_out(cx),
            cx,
        )
    }

    /// Email 与 Member ID 两行。两行都排在"登录方式 + 徽标"下方;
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

    /// 单条 `标签: 值` 行。值列右对齐,与余额卡的金额列、其它设置页的
    /// 「左标签 + 右值」行保持同一形态。
    ///
    /// `copyable` 为真时整行响应点击并切换到"已复制"文案;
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
        let row = account_member_row_layout(
            self.tokens.metrics.settings_row_gap,
            self.tokens.metrics.ui_text_sm,
            self.i18n.t(label_key).to_string(),
            value_text,
            color,
            self.tokens.ui.text,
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
        account_control_slot(self.help_outline_button_with_disabled(
            self.i18n.t(label_key).to_string(),
            icon,
            sign_in_busy,
            |this, _, _, cx| {
                let _ = this.begin_taim_member_sign_in(cx);
            },
            cx,
        ))
    }

    /// 状态徽标。`signed_in` 走 `signed_in` 键,否则走 `signed_out`;两者都复用
    /// 同一个 `text_badge`,只换文案与色调(spec §3.1 / §3.2 的徽标)。
    fn account_status_badge(&self, signed_in: bool) -> AnyElement {
        let (key, color) = if signed_in {
            ("settings_view.account.signed_in", 0x22c55e)
        } else {
            ("settings_view.account.signed_out", self.tokens.ui.text_muted)
        };
        // 徽标是行尾固定控件,不参与左侧空间的伸缩。
        div()
            .flex_none()
            .child(self.text_badge(self.i18n.t(key).to_string(), color))
            .into_any_element()
    }

    /// 配置缺失(spec §3.3 取舍)的占位。这里不渲染按钮,
    /// 给一行"—"提示用户本卡目前不可交互。
    fn account_unavailable_placeholder(&self) -> AnyElement {
        // spec 没有为这种状态定 i18n key;用现有的 `signed_out` 文案复用,
        // 语义接近"现在不展示可用会话"。避免另开键位的 11 包同步工作。
        account_control_slot(
            div()
                .text_size(px(self.tokens.metrics.ui_text_sm))
                .text_color(rgb(self.tokens.ui.text_muted))
                .child(
                    self.i18n
                        .t("settings_view.account.signed_out")
                        .to_string(),
                )
                .into_any_element(),
        )
    }

}

/// 左侧操作槽里的控件槽。
///
/// 槽本身是 `flex_none`:按钮是块级元素,放进可伸缩的左列会被拉成整列宽,
/// 空间足够时"Sign in with Apple"显得异常长。固定成内容宽后,槽在窄窗口
/// 下由左列的换行兜底。
fn account_control_slot(control: AnyElement) -> AnyElement {
    div().flex_none().child(control).into_any_element()
}

/// 账号卡片顶行:左侧操作槽 + 右侧控件组。
///
/// 沿用其它设置页 `setting_row` 的「左列 + 右控件」结构:
/// 左列 `flex_1` + `min_w(SETTINGS_ROW_LABEL_MIN_WIDTH)` + 同值 `flex_basis`,
/// 右侧控件组保持自然宽,靠 `flex_wrap` 在窄窗口整组换到下一行。
///
/// 抽成独立函数是为了能脱离 `WorkspaceApp` 做布局回归测试。
///
/// 左列的 `flex_basis` 必须是最小宽度而不是 0:basis 为 0 时 flex 换行判定为
/// "一行放得下",左列被压到 0 宽,里面的固定宽控件(Log out 按钮)随即溢出并
/// 压到右侧控件上。
fn account_action_row_layout(
    row_gap: f32,
    action: AnyElement,
    trailing: Vec<AnyElement>,
) -> AnyElement {
    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(row_gap))
        .child(
            div()
                .flex_1()
                .min_w(px(SETTINGS_ROW_LABEL_MIN_WIDTH))
                .flex_basis(px(SETTINGS_ROW_LABEL_MIN_WIDTH))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(row_gap))
                .child(action),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(row_gap))
                .children(trailing),
        )
        .into_any_element()
}

/// 账号卡片的行序装配。
///
/// 顶行(登录方式 + 状态徽标)→ 身份行 → 副文案 → 登出末行。
///
/// 登出独立成行是产品决定,不是排版巧合:它会清掉内存会话并删除钥匙串条目,
/// MVP 又不做二次确认(见 `taim-doc/帐号页/Account-MVP.md` §3.3),与状态徽标挤在一排
/// 会让破坏性操作紧贴状态指示、误触距离过近;窄窗口下两者折行后上下堆叠,
/// 也失去"徽标在行尾"的语义。形态对齐余额卡的 `Top up`:破坏性入口靠左独占一行。
///
/// 抽成独立函数是为了能脱离 `WorkspaceApp` 做行序回归测试。
fn account_card_rows(
    row_gap: f32,
    action: AnyElement,
    badge: AnyElement,
    member_rows: Option<AnyElement>,
    hint_row: AnyElement,
    logout_button: Option<AnyElement>,
) -> Vec<AnyElement> {
    let action_row = account_action_row_layout(row_gap, action, vec![badge]);
    let mut rows = vec![action_row];
    if let Some(member_rows) = member_rows {
        rows.push(member_rows);
    }
    rows.push(hint_row);
    if let Some(logout_button) = logout_button {
        rows.push(account_logout_row_layout(row_gap, logout_button));
    }
    rows
}

/// 余额卡的金额列。
///
/// 定宽、右对齐,与账号卡的值列共用同一宽度和同一对齐方式。
fn balance_value_column(text_size: f32, amount: String, color: u32) -> Div {
    div()
        .flex_none()
        .min_w(px(BALANCE_AMOUNT_COLUMN_MIN_WIDTH))
        .text_align(gpui::TextAlign::Right)
        .text_size(px(text_size))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(rgb(color))
        .child(amount)
}

/// 余额卡的「币种: 金额」行。
///
/// 右侧金额列定宽并右对齐,与账号卡的值列共用同一宽度,两张卡的右侧值
/// 因此落在同一条竖线上。
///
/// 抽成独立函数是为了能脱离 `WorkspaceApp` 做对齐回归测试。
fn balance_value_row_layout(
    row_gap: f32,
    text_size: f32,
    currency: String,
    amount: String,
    color: u32,
) -> AnyElement {
    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(row_gap))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(text_size))
                .text_color(rgb(color))
                .child(currency),
        )
        .child(balance_value_column(text_size, amount, color))
        .into_any_element()
}

/// 账号卡的值列。
///
/// 定宽、右对齐,与余额卡的金额列共用同一宽度和同一对齐方式。
fn account_value_column(text_size: f32, value: String, color: u32) -> Div {
    div()
        .flex_none()
        .min_w(px(BALANCE_AMOUNT_COLUMN_MIN_WIDTH))
        .max_w(px(BALANCE_AMOUNT_COLUMN_MIN_WIDTH))
        .truncate()
        .text_align(gpui::TextAlign::Right)
        .text_size(px(text_size))
        .text_color(rgb(color))
        .child(value)
}

/// 账号卡的「标签: 值」行。
///
/// 左侧标签列吃掉剩余空间,右侧值列定宽并右对齐,值列右缘与余额卡的金额列
/// 落在同一条竖线上。窄窗口下整行换行,值列仍保持自身宽度。
///
/// 抽成独立函数是为了能脱离 `WorkspaceApp` 做对齐回归测试。
fn account_member_row_layout(
    row_gap: f32,
    text_size: f32,
    label: String,
    value: String,
    value_color: u32,
    label_color: u32,
) -> Div {
    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(row_gap))
        .child(
            div()
                .flex_1()
                .min_w(px(SETTINGS_ROW_LABEL_MIN_WIDTH))
                .flex_basis(px(SETTINGS_ROW_LABEL_MIN_WIDTH))
                .text_size(px(text_size))
                .text_color(rgb(label_color))
                .child(label),
        )
        .child(account_value_column(text_size, value, value_color))
}

/// 登出按钮所在的末行。
///
/// 破坏性操作独占一行并靠左,与状态徽标所在的顶行分离。
///
/// 抽成独立函数是为了能脱离 `WorkspaceApp` 做布局回归测试。
fn account_logout_row_layout(row_gap: f32, logout: AnyElement) -> AnyElement {
    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(row_gap))
        .child(div().flex_none().child(logout))
        .into_any_element()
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

    /// 顶行布局夹具:模拟已登录态 —— 左侧是登录方式标签(固定宽),
    /// 右侧是固定宽的徽标。两者宽度之和超过窄窗口可用宽度时,右侧必须换行。
    struct AccountRowFixture;

    impl Render for AccountRowFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            // `AnyElement` 不可克隆,每次渲染重新构造。
            let action = div()
                .flex_none()
                .w(px(160.0))
                .child("Sign in with Apple")
                .debug_selector(|| "account-row-action".to_string())
                .into_any_element();
            let trailing = vec![div()
                .flex_none()
                .w(px(80.0))
                .child("badge")
                .debug_selector(|| "account-row-trailing".to_string())
                .into_any_element()];
            account_action_row_layout(8.0, action, trailing)
        }
    }

    /// 登出末行夹具:生产里 `account_logout_row` 把按钮放进 `flex_none` 槽里。
    /// 按钮本身是块级元素,若槽缺 `flex_none`,它会撑满整行。
    struct AccountLogoutRowFixture;

    impl Render for AccountLogoutRowFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let logout = div()
                .child("Log out")
                .debug_selector(|| "account-logout-button".to_string())
                .into_any_element();
            account_logout_row_layout(8.0, logout)
        }
    }

    /// 整卡夹具:走生产装配函数 `account_card_rows`,堆叠已登录态的四行,
    /// 用于验证登出按钮与状态徽标落在不同的行上。
    struct AccountCardFixture;

    impl Render for AccountCardFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let action = div()
                .flex_none()
                .w(px(160.0))
                .child("Sign in with Apple")
                .debug_selector(|| "account-row-action".to_string())
                .into_any_element();
            let badge = div()
                .flex_none()
                .w(px(80.0))
                .child("badge")
                .debug_selector(|| "account-row-trailing".to_string())
                .into_any_element();
            let member_rows = div()
                .w_full()
                .child("Email / Member ID")
                .debug_selector(|| "account-member-rows".to_string())
                .into_any_element();
            let hint_row = div()
                .w_full()
                .child("hint")
                .debug_selector(|| "account-hint-row".to_string())
                .into_any_element();
            let logout_button = div()
                .child("Log out")
                .debug_selector(|| "account-logout-button".to_string())
                .into_any_element();

            let rows = account_card_rows(
                8.0,
                action,
                badge,
                Some(member_rows),
                hint_row,
                Some(logout_button),
            );
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(rows)
                .into_any_element()
        }
    }

    /// 模拟未登录态的夹具:左侧是登录按钮 —— 生产里 `account_signed_out_action`
    /// 用 `account_control_slot` 包住按钮,槽固定为内容宽。
    struct AccountBlockActionFixture;

    impl Render for AccountBlockActionFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let action = account_control_slot(
                div()
                    .child("Sign in with Apple")
                    .debug_selector(|| "account-row-action".to_string())
                    .into_any_element(),
            );
            account_action_row_layout(8.0, action, Vec::new())
        }
    }

    /// 窄窗口下右侧控件组必须整体换到下一行,不能与左侧操作槽重叠。
    ///
    /// 回归测试:左列曾用 `flex_1` + `min_w(0)`,basis 为 0 时 flex 判定
    /// "一行放得下",左列被压到只剩徽标宽度,固定宽控件随即溢出并压在徽标上。
    #[gpui::test]
    fn account_row_wraps_trailing_controls_instead_of_overlapping(
        cx: &mut gpui::TestAppContext,
    ) {
        let (_, cx) = cx.add_window_view(|_, _| AccountRowFixture);
        cx.simulate_resize(gpui::size(px(200.0), px(120.0)));
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });

        let action = cx.debug_bounds("account-row-action").expect("action bounds");
        let trailing = cx
            .debug_bounds("account-row-trailing")
            .expect("trailing bounds");

        // 换行后两者上下分行,横向投影允许相交;只有矩形整体相交才算重叠。
        let rectangles_intersect = action.right() > trailing.left()
            && trailing.right() > action.left()
            && action.bottom() > trailing.top()
            && trailing.bottom() > action.top();
        assert!(
            !rectangles_intersect,
            "右侧控件组不得与左侧操作重叠: action={action:?} trailing={trailing:?}"
        );
        assert!(
            trailing.right() <= px(200.0),
            "右侧控件组不得溢出卡片右边界: trailing={trailing:?}"
        );
    }

    /// 宽度充足时左侧控件保持内容宽度,不被左列弹性拉长。
    ///
    /// 回归测试:未登录态的登录按钮曾直接放在左列里,块级元素在可伸缩的
    /// 父容器中会撑满整列,空间足够时"Sign in with Apple"显得异常长。
    #[gpui::test]
    fn account_row_keeps_the_left_slot_at_content_width(cx: &mut gpui::TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| AccountBlockActionFixture);
        cx.simulate_resize(gpui::size(px(900.0), px(120.0)));
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });

        let action = cx.debug_bounds("account-row-action").expect("action bounds");
        assert!(
            action.size.width < px(400.0),
            "左侧控件应保持内容宽度,不得随左列拉伸: action={action:?}"
        );
    }

    /// 登出按钮独占卡片末行,与状态徽标分行。
    ///
    /// 回归测试:登出按钮曾与状态徽标同处行尾控件组。徽标是状态指示,
    /// 登出会清掉内存会话并删除钥匙串条目且不做二次确认,两者挤在一排
    /// 会让破坏性操作紧贴状态指示;窄窗口下两控件折行后上下堆叠,
    /// 也失去"徽标在行尾"的语义。
    #[gpui::test]
    fn account_logout_sits_on_its_own_row_below_the_status_badge(
        cx: &mut gpui::TestAppContext,
    ) {
        let (_, cx) = cx.add_window_view(|_, _| AccountCardFixture);
        cx.simulate_resize(gpui::size(px(900.0), px(400.0)));
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });

        let badge = cx
            .debug_bounds("account-row-trailing")
            .expect("badge bounds");
        let logout = cx
            .debug_bounds("account-logout-button")
            .expect("logout bounds");

        assert!(
            logout.top() >= badge.bottom(),
            "登出按钮不得与状态徽标同处一行: badge={badge:?} logout={logout:?}"
        );
    }

    /// 登出按钮保持内容宽度并靠左,不随末行拉伸成整行宽。
    ///
    /// 形态对齐余额卡的 `Top up`:破坏性/成组入口靠左、内容宽。
    #[gpui::test]
    fn account_logout_row_keeps_the_button_at_content_width(cx: &mut gpui::TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| AccountLogoutRowFixture);
        cx.simulate_resize(gpui::size(px(900.0), px(120.0)));
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });

        let button = cx
            .debug_bounds("account-logout-button")
            .expect("logout button bounds");
        assert!(
            button.size.width < px(400.0),
            "登出按钮应保持内容宽度,不得随末行拉伸: button={button:?}"
        );
        assert!(
            button.left() < px(100.0),
            "登出按钮应靠左对齐,与余额卡的充值入口同一形态: button={button:?}"
        );
    }

    /// 账号卡的值列与余额卡的金额列必须同为右对齐。
    ///
    /// 回归测试:账号卡的 Email / Member ID 值列曾用 `flex_1` 左对齐,落在
    /// 标签与卡片右缘之间的中间位置;余额卡的金额列却贴住卡片右缘。
    /// 同一页两张卡的值分处两条不同的竖线,读起来像两套对齐规则。
    ///
    /// 这里断言的是值列自身声明的对齐方式,而不是盒子右缘:值列改成
    /// `flex_1` 后盒子右缘不变(仍贴卡片右缘),只有文字的对齐方式变了,
    /// 因此盒子几何断言拦不住这个回退。
    #[test]
    fn account_and_balance_value_columns_are_both_right_aligned() {
        let mut account_value = account_value_column(12.0, "demo@example.com".to_string(), 0x111111);
        let mut balance_value = balance_value_column(12.0, "10.00".to_string(), 0x111111);

        assert_eq!(
            account_value.style().text.text_align,
            Some(gpui::TextAlign::Right),
            "账号卡的 Email / Member ID 值列必须右对齐"
        );
        assert_eq!(
            balance_value.style().text.text_align,
            Some(gpui::TextAlign::Right),
            "余额卡的金额列必须右对齐"
        );
    }
}
