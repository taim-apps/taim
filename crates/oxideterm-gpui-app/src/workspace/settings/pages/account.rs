// Settings → Account 页面。形态严格对齐 `taim-doc/帐号页/Account-MVP.md` §3:
//
// - 三张卡片:账号卡 + AI 用量卡 + 端到端加密卡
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
use crate::workspace::payment::PaymentState;
use crate::workspace::settings::controls::SETTINGS_ROW_LABEL_MIN_WIDTH;
use crate::workspace::vault_gate::{VaultDialog, VaultGateStage};
use oxideterm_gpui_ui::{CheckboxOptions, checkbox_with};

/// 取不到值时的占位符。纯 ASCII 且无需翻译,故不进 11 语言包。
const ACCOUNT_VALUE_PLACEHOLDER: &str = "—";

/// 账号卡值列的最小宽度。表头与各值行共用同一宽度,
/// 右对齐后值纵向对齐;窄窗口下值列按内容收缩,不会挤出卡片。
const ACCOUNT_VALUE_COLUMN_MIN_WIDTH: f32 = 96.0;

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

    /// AI 用量卡片。按额度批次逐条列出「已用 X% · 到期 YYYY-MM-DD」，
    /// 下面挂"购买 AI 包"与"恢复购买"两个入口。
    ///
    /// **不显示任何金额**：额度只是消耗进度，金额是平台内部计价单位。
    /// 用户看到金额就会把订阅费与额度并列比较，算出「付 ¥39 得 ¥15，亏了」。
    /// 欠费同理——只提示有欠费，不给数字。
    ///
    /// 额度取数失败时**静默回落空态**,与 email / Member ID 的既有约定一致:
    /// 账号页不因一次网络抖动弹错误通知。
    fn balance_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(AccountState::is_signed_in);
        let grants = self.active_grants();

        let mut rows: Vec<AnyElement> = Vec::new();
        if signed_in && grants.is_empty() {
            rows.push(self.balance_empty_row());
        } else {
            for grant in &grants {
                rows.push(self.grant_usage_row(grant));
            }
            if self.has_debt() {
                rows.push(self.balance_debt_row());
            }
        }
        rows.push(self.balance_actions_row(signed_in, cx));

        self.settings_card("settings_view.account.balance_title", "", rows)
    }

    /// 当前生效中的额度批次。
    ///
    /// 只取 `ACTIVE` 的批次：已过期与已回收的批次不该出现在「当前用量」里，
    /// 否则用户会看到一条早已归零的额度行。
    fn active_grants(&self) -> Vec<&taim_member::BalanceGrantPayload> {
        self.payment
            .grants
            .iter()
            .filter(|grant| grant.status.eq_ignore_ascii_case("ACTIVE"))
            .collect()
    }

    /// 是否有欠费。
    ///
    /// 欠费是账户级的事实，不在批次上：扣减超支时余额会欠，欠费挂在账户上。
    /// 这里只取「有没有」这一位事实——金额不进入展示链路。
    fn has_debt(&self) -> bool {
        self.payment
            .balances
            .iter()
            .any(|account| PaymentState::has_debt(account))
    }

    /// 一条额度批次：左侧批次名，右侧「已用 X% · 到期日期」。
    ///
    /// 批次名取自来源类型：订阅赠送、AI 包、注册赠送是三条独立的额度线，
    /// 用户需要能分辨自己看到的是哪一条。
    fn grant_usage_row(&self, grant: &taim_member::BalanceGrantPayload) -> AnyElement {
        let percent = grant.used_percent.unwrap_or(0);
        let usage = self
            .i18n
            .t("settings_view.account.grant_used_percent")
            .replace("{{percent}}", &percent.to_string());
        let detail = match grant.expires_at {
            Some(expires_at) => {
                let date = self.format_grant_expiry(expires_at);
                self.i18n
                    .t("settings_view.account.grant_expires_at")
                    .replace("{{date}}", &date)
            }
            None => self.i18n.t("settings_view.account.grant_no_expiry").to_string(),
        };
        account_action_row_layout(
            self.tokens.metrics.settings_row_gap,
            div()
                .text_size(px(self.tokens.metrics.ui_text_sm))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(self.tokens.ui.text))
                .child(self.grant_source_label(grant))
                .into_any_element(),
            vec![div()
                .flex_none()
                .text_size(px(self.tokens.metrics.ui_text_xs))
                .text_color(rgb(self.tokens.ui.text_muted))
                .text_align(gpui::TextAlign::Right)
                .child(format!("{usage} · {detail}"))
                .into_any_element()],
        )
    }

    /// 批次名。
    ///
    /// 取自来源类型而不是商品键：商品键是业务标识（`taim_ai_pack`），
    /// 拿它当标签展示给用户不合适。
    fn grant_source_label(&self, grant: &taim_member::BalanceGrantPayload) -> String {
        let key = match grant.source_type.as_str() {
            "SUBSCRIPTION" => "settings_view.account.grant_source_subscription",
            "REGISTRATION" => "settings_view.account.grant_source_registration",
            _ => "settings_view.account.grant_source_one_time",
        };
        self.i18n.t(key).to_string()
    }

    /// 到期日按本地时区格式化。
    ///
    /// 后端给的是 UTC epoch 毫秒；到期日是用户本地日历上的那一天，
    /// 因此先换到本地时区再格式化。
    fn format_grant_expiry(&self, expires_at_millis: i64) -> String {
        let Some(datetime) = chrono::DateTime::from_timestamp_millis(expires_at_millis) else {
            return ACCOUNT_VALUE_PLACEHOLDER.to_string();
        };
        datetime
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d")
            .to_string()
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
    ///
    /// 未订阅时开关置灰并说明原因：云同步是 Pro 权益，
    /// 让用户点了才被服务端拒绝，等于把失败反馈推迟到用户已经动手之后。
    /// 入口仍然可见，隐藏会让用户以为这个能力不存在。
    fn vault_cloud_sync_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let subscribed = self.payment.has_active_subscription();
        let hint_key = if subscribed {
            "settings_view.account.vault_cloud_sync_hint"
        } else {
            "settings_view.account.vault_sync_subscription_required"
        };
        let mut control = checkbox_with(
            &self.tokens,
            "settings_view.account.vault_cloud_sync_label".to_owned(),
            String::new(),
            self.vault_cloud_sync_enabled(),
            CheckboxOptions {
                focused: false,
                disabled: !subscribed,
            },
        );
        if subscribed {
            control = control.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, _window, cx| {
                    this.toggle_vault_cloud_sync(cx);
                    cx.stop_propagation();
                }),
            );
        }
        self.setting_row(
            "settings_view.account.vault_cloud_sync_label",
            hint_key,
            control.into_any_element(),
            cx,
        )
    }

    /// 无额度记录时的一行提示。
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

    /// 欠费提示行。
    ///
    /// 只提示「有欠费」不给金额：金额是平台内部计价单位，
    /// 展示它会让用户把欠费与额度并列比较，而额度本身都不带金额。
    fn balance_debt_row(&self) -> AnyElement {
        div()
            .w_full()
            .min_w(px(0.0))
            .text_size(px(self.tokens.metrics.ui_text_xs))
            .text_color(rgb(0xef4444))
            .child(self.i18n.t("settings_view.account.balance_debt").to_string())
            .into_any_element()
    }

    /// "购买 AI 包"与"恢复购买"两个按钮一行。
    ///
    /// 未登录时两者都不可用：没有会员身份就没有 `appAccountToken`，
    /// 购买会产生无归属的交易。
    ///
    /// AI 包入口在非商店形态下不渲染：那里没有 StoreKit，
    /// 按钮点下去必然失败。
    fn balance_actions_row(&self, signed_in: bool, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.payment.operation.is_some();
        let disabled = !signed_in || busy;
        let mut buttons: Vec<AnyElement> = Vec::new();
        if self.can_purchase_on_this_build() {
            let buy_pack = self.help_outline_button_with_disabled(
                self.i18n.t("settings_view.account.buy_ai_pack").to_string(),
                LucideIcon::Zap,
                disabled,
                |this, _, _, cx| this.open_ai_pack_purchase(cx),
                cx,
            );
            buttons.push(div().flex_none().child(buy_pack).into_any_element());
        }
        let restore = self.help_outline_button_with_disabled(
            self.i18n.t("settings_view.account.restore_purchases").to_string(),
            LucideIcon::RotateCcw,
            disabled,
            |this, _, _, cx| this.restore_purchases(cx),
            cx,
        );
        buttons.push(div().flex_none().child(restore).into_any_element());
        div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .children(buttons)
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

/// 账号卡的值列。
///
/// 定宽、右对齐,与账号卡的其它行共用同一宽度和同一对齐方式。
fn account_value_column(text_size: f32, value: String, color: u32) -> Div {
    div()
        .flex_none()
        .min_w(px(ACCOUNT_VALUE_COLUMN_MIN_WIDTH))
        .max_w(px(ACCOUNT_VALUE_COLUMN_MIN_WIDTH))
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

    /// 账号卡的值列必须右对齐。
    ///
    /// 回归测试:账号卡的 Email / Member ID 值列曾用 `flex_1` 左对齐,落在
    /// 标签与卡片右缘之间的中间位置,与卡内其它值分处两条不同的竖线。
    ///
    /// 这里断言的是值列自身声明的对齐方式,而不是盒子右缘:值列改成
    /// `flex_1` 后盒子右缘不变(仍贴卡片右缘),只有文字的对齐方式变了,
    /// 因此盒子几何断言拦不住这个回退。
    #[test]
    fn account_value_column_is_right_aligned() {
        let mut account_value = account_value_column(12.0, "demo@example.com".to_string(), 0x111111);

        assert_eq!(
            account_value.style().text.text_align,
            Some(gpui::TextAlign::Right),
            "账号卡的 Email / Member ID 值列必须右对齐"
        );
    }
}
