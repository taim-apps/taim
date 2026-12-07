// Settings → Account 页面。形态严格对齐 `taim-doc/帐号页/Account-MVP.md` §3:
//
// - 四张卡片:账号卡 + Taim Pro 订阅卡 + AI 用量卡 + 端到端加密卡
// - 已登录态:`sign_in_with_apple` 标签 + `signed_in` 徽标(顶行)+ email / Member ID 行
//   + `session_restore_hint` 副文案 + `logout` 按钮(独占末行)
// - 未登录态:`sign_in_with_apple` 按钮(触发 `begin_taim_member_sign_in`)+ `signed_out` 徽标
// - 登录中:按钮置灰 + 文本切换到 `signing_in`(URL 状态由 `signin_task` 单源决定)
// - 错误回退:不弹本卡内模态,复用既有的 `SignInOutcome` 通知中心(§5 硬约束 S-3 / §8)
//
// 订阅、订阅派生的额度、单独购买的额度包是三件独立的事,分别落在三张卡上:
// 订阅决定 Pro 权益,额度批次决定云端 AI 可用性,额度包是一次性商品。
// 混在一列里会让用户分不清自己看到的是哪一条。
//
// 状态读取:登录态来自 `AccountState::is_signed_in()`,单一真相源;
// 这里不再发起任何 `fetch_account_info` 类的网络请求 —— 取数由
// `workspace/member.rs` 的 `refresh_account_member` 在进入页签与登录成功后触发。

use super::*;
use crate::workspace::member::AccountState;
use crate::workspace::payment::{PaymentState, PaywallProductLine};
use crate::workspace::settings::controls::SETTINGS_ROW_LABEL_MIN_WIDTH;
use crate::workspace::vault_gate::{VaultDialog, VaultGateStage};
use oxideterm_gpui_ui::{CheckboxOptions, checkbox_with};
use oxideterm_settings::VaultSettings;

/// 取不到值时的占位符。纯 ASCII 且无需翻译,故不进 11 语言包。
const ACCOUNT_VALUE_PLACEHOLDER: &str = "—";

/// 账号卡值列的最小宽度。表头与各值行共用同一宽度,
/// 右对齐后值纵向对齐;窄窗口下值列按内容收缩,不会挤出卡片。
const ACCOUNT_VALUE_COLUMN_MIN_WIDTH: f32 = 96.0;

/// "已复制"提示的停留时长。超过后 UI 自动回到 id 本身。
const ACCOUNT_COPY_HINT_DURATION: std::time::Duration = std::time::Duration::from_secs(2);

impl WorkspaceApp {
    /// 按 section 标识把帐号页的四张卡片路由到应用层的宿主渲染。
    ///
    /// 卡片需要读取登录态、订阅和额度等只有应用层持有的状态；设置视图
    /// 只负责按页签顺序给每个 section 分派标识。
    pub(in crate::workspace) fn render_account_section(
        &mut self,
        section: SettingsSectionId,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match section {
            SettingsSectionId::AccountProfile => self.account_card(cx),
            SettingsSectionId::AccountSubscription => self.subscription_card(cx),
            SettingsSectionId::AccountUsage => self.balance_card(cx),
            SettingsSectionId::AccountVault => self.vault_card(cx),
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

    /// Taim Pro 订阅卡片。
    ///
    /// 订阅与额度是**两路独立信号**：订阅决定 Pro 权益（端到端加密云同步等），
    /// 额度决定云端 AI 可用性。单独买 AI 包的人额度充足但没有订阅，
    /// 因此订阅状态必须独立成卡，不能混进额度批次里。
    ///
    /// 未登录时整段不渲染：没有账号就没有订阅可查。
    fn subscription_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(AccountState::is_signed_in);
        if !signed_in {
            return div().into_any_element();
        }
        // 订阅状态还没查到时不判断「未订阅」：此刻显示「未订阅」会让
        // 订阅用户以为自己已失效。
        let Some(status) = self.payment.subscription_status.as_ref() else {
            return self.settings_card(
                "settings_view.account.subscription_title",
                "",
                vec![self.subscription_status_row(
                    "settings_view.account.subscription_status_checking",
                    "settings_view.account.subscription_status_checking",
                    None,
                )],
            );
        };
        let mut rows = vec![self.subscription_status_row(
            "settings_view.account.subscription_status_label",
            if status.active {
                "settings_view.account.subscription_status_active"
            } else {
                "settings_view.account.subscription_status_inactive"
            },
            Some(if status.active {
                self.tokens.ui.success
            } else {
                self.tokens.ui.text_muted
            }),
        )];
        // 周期只在订阅生效时才有意义：失效订阅的结束时间已经是过去。
        if status.active {
            rows.push(self.subscription_period_row(status));
        }
        rows.push(self.subscription_benefits_row());
        rows.push(self.subscription_actions_row(signed_in, cx));

        self.settings_card("settings_view.account.subscription_title", "", rows)
    }

    /// 订阅状态行：左侧标签，右侧状态徽标。
    ///
    /// 形态与账号卡的登录状态徽标一致：徽标是状态指示，不与操作入口同行。
    fn subscription_status_row(
        &self,
        label_key: &str,
        badge_key: &str,
        color: Option<u32>,
    ) -> AnyElement {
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
                .child(self.text_badge(self.i18n.t(badge_key).to_string(), color))
                .into_any_element()
        });
        account_action_row_layout(
            self.tokens.metrics.settings_row_gap,
            label,
            trailing.into_iter().collect(),
        )
    }

    /// 当前订阅周期行：左侧标签，右侧起止时间。
    ///
    /// 时间按本地时区展示：周期边界是用户本地时间轴上的时刻。
    /// 只在订阅生效时渲染。
    fn subscription_period_row(
        &self,
        status: &taim_member::SubscriptionStatusPayload,
    ) -> AnyElement {
        let value = match (status.start_at, status.end_at) {
            (Some(start), Some(end)) => self
                .i18n
                .t("settings_view.account.subscription_period_value")
                .replace("{{start}}", &format_local_datetime(start))
                .replace("{{end}}", &format_local_datetime(end)),
            _ => self
                .i18n
                .t("settings_view.account.subscription_period_unknown")
                .to_string(),
        };
        subscription_period_row_layout(
            self.tokens.metrics.settings_row_gap,
            self.tokens.metrics.ui_text_sm,
            self.i18n
                .t("settings_view.account.subscription_period_row")
                .to_string(),
            value,
            self.tokens.ui.text,
            self.tokens.ui.text_muted,
        )
    }

    /// Pro 权益清单行。
    ///
    /// 权益条目与付费墙里的一致：账号页是订阅生效后的常态视图，
    /// 付费墙是购买前的引导视图，两处必须给用户同一份承诺。
    fn subscription_benefits_row(&self) -> AnyElement {
        let mut benefits = div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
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
        ] {
            benefits = benefits.child(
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
                                rgb(self.tokens.ui.saturated_green),
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(self.tokens.metrics.ui_text_xs))
                            .text_color(rgb(self.tokens.ui.text_muted))
                            .child(self.i18n.t(feature_key).to_string()),
                    ),
            );
        }
        benefits.into_any_element()
    }

    /// 订阅卡的操作行：订阅 / 续订 + 恢复购买。
    ///
    /// 未订阅时给「订阅」，已订阅时给「续订」：两者开的是同一个付费墙，
    /// 区别只在文案——续订一次与首次订阅的用户心智不同。
    ///
    /// 这个入口只开订阅那条产品线：订阅卡里出现额度包会让用户以为
    /// 额度包也是订阅的一种。
    ///
    /// 恢复购买放在这里而不是用量卡：一次性商品（AI 包）在苹果侧按消耗型申报，
    /// 不出现在 `currentEntitlements`，「恢复购买」恢复不了它们；
    /// 它恢复的只有订阅。
    fn subscription_actions_row(&self, signed_in: bool, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.payment.operation.is_some();
        let disabled = !signed_in || busy;
        let active = self.payment.has_active_subscription();
        let (label_key, icon) = if active {
            (
                "settings_view.account.subscription_renew",
                LucideIcon::RefreshCw,
            )
        } else {
            ("settings_view.account.subscription_subscribe", LucideIcon::Zap)
        };
        let subscribe = self.help_outline_button_with_disabled(
            self.i18n.t(label_key).to_string(),
            icon,
            disabled,
            |this, _, _, cx| this.open_payment_panel(PaywallProductLine::Subscription, cx),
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
            .child(div().flex_none().child(subscribe))
            .child(div().flex_none().child(restore))
            .into_any_element()
    }

    /// AI 用量卡片。按来源把额度批次分组，逐条列出
    /// 「已用 X% · 到期 YYYY-MM-DD HH:MM:SS」。
    ///
    /// **不显示任何金额**：额度只是消耗进度，金额是平台内部计价单位。
    /// 用户看到金额就会把订阅费与额度并列比较，算出「付 ¥39 得 ¥15，亏了」。
    /// 欠费同理——只提示有欠费，不给数字。
    ///
    /// 额度取数失败时**静默回落空态**,与 email / Member ID 的既有约定一致:
    /// 账号页不因一次网络抖动弹错误通知。
    fn balance_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(AccountState::is_signed_in);
        let grants = self.active_grants();

        let mut rows: Vec<AnyElement> = Vec::new();
        if signed_in && grants.is_empty() {
            rows.push(self.balance_empty_row());
        } else {
            // 按来源分组：三额度线的来源不同，混在一列平铺会让用户
            // 分不清看到的是订阅送的、单独买的还是试用的。
            for group in GrantSourceGroup::all() {
                let members: Vec<&taim_member::BalanceGrantPayload> = grants
                    .iter()
                    .copied()
                    .filter(|grant| grant_source_group(&grant.source_type) == group)
                    .collect();
                if members.is_empty() {
                    continue;
                }
                rows.push(self.grant_group_header(group, members.len()));
                for grant in members {
                    rows.push(self.grant_usage_row(grant));
                }
            }
            if self.has_debt() {
                rows.push(self.balance_debt_row());
            }
        }
        rows.push(self.balance_actions_row(signed_in, cx));

        self.settings_card_with_title_action(
            "settings_view.account.balance_title",
            self.balance_refresh_action(cx),
            rows,
        )
    }

    /// 一组额度的分组标题。
    ///
    /// 带条数：同一来源可能有多批（多次购买、跨周期），条数让用户知道
    /// 下面看到的是一批还是几批。
    fn grant_group_header(&self, group: GrantSourceGroup, count: usize) -> AnyElement {
        div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(self.tokens.metrics.settings_row_gap))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(self.tokens.ui.text_secondary))
                    .child(self.i18n.t(group.label_key()).to_string()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(count.to_string()),
            )
            .into_any_element()
    }

    /// 卡片标题旁的刷新动作。
    ///
    /// 额度会随时间失效（批次到期、订阅被取消），页面上的数字随时可能过期。
    /// 用户不该为了看到当下的事实而重新进一次页签，因此在卡片里给出显式刷新。
    fn balance_refresh_action(&self, cx: &mut Context<Self>) -> AnyElement {
        self.workspace_tooltip_icon_button(
            LucideIcon::RefreshCw,
            14.0,
            rgb(self.tokens.ui.text_muted),
            IconButtonOptions {
                hover_background: Some(rgb(self.tokens.ui.bg_hover)),
                ..IconButtonOptions::opaque_toolbar(24.0, ButtonRadius::Sm)
            },
            self.i18n.t("settings_view.account.balance_refresh").to_string(),
            "account-balance-refresh",
            true,
            cx.listener(|this, _event, _window, cx| {
                this.refresh_account_balance(cx);
                this.refresh_subscription_status(cx);
                cx.stop_propagation();
            }),
            cx.entity(),
        )
    }

    /// 当前生效中的额度批次。
    ///
    /// 除了 `ACTIVE` 状态，还要求批次未过到期时间：服务端的定时任务每 10 分钟
    /// 才把过期批次改写为 `EXPIRED`，在它跑到之前状态仍是 `ACTIVE`。
    /// 判定口径与服务端的可用余额查询（`expires_at > now`）保持一致，
    /// 否则用户会看到一条早已归零的额度行。
    fn active_grants(&self) -> Vec<&taim_member::BalanceGrantPayload> {
        let now_millis = chrono::Utc::now().timestamp_millis();
        self.payment
            .grants
            .iter()
            .filter(|grant| grant_is_usable(grant, now_millis))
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

    /// 一条额度批次：右侧「已用 X% · 到期日期」。
    ///
    /// 左侧不重复来源名：分组标题已经说明了这条额度属于哪条线，
    /// 再写一遍会让用户看到两行同样的字。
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
            div().flex_none().into_any_element(),
            vec![div()
                .flex_none()
                .text_size(px(self.tokens.metrics.ui_text_xs))
                .text_color(rgb(self.tokens.ui.text_muted))
                .text_align(gpui::TextAlign::Right)
                .child(format!("{usage} · {detail}"))
                .into_any_element()],
        )
    }

    /// 到期时间按本地时区格式化。
    ///
    /// 后端给的是 UTC epoch 毫秒；到期时间是用户本地时间轴上的一个时刻，
    /// 因此先换到本地时区再格式化，并带上时分秒：额度按秒级到期，
    /// 只显示日期会让用户看不出额度是否已经归零。
    fn format_grant_expiry(&self, expires_at_millis: i64) -> String {
        format_grant_expiry(expires_at_millis)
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
        //
        // 查失败与还在查是两件事：还在查是进行时，失败是终态。两者都拿不到
        // 状态，但前者会自己变成后者，界面不该一直停在「正在检查」上。
        let Some(status) = self.vault_gate.status else {
            let checking_key = if self.vault_gate.stage == VaultGateStage::Failed {
                "settings_view.account.vault_check_failed"
            } else {
                "settings_view.account.vault_checking"
            };
            let mut rows = vec![self.vault_status_row(checking_key, None)];
            if self.vault_gate.stage == VaultGateStage::Failed {
                rows.push(self.vault_retry_row(cx));
            }
            return self.settings_card("settings_view.account.vault_section_title", "", rows);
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
            // 通知通道状态只在云同步打开时才有意义：开关关着时通道根本不会
            // 建立，显示「未连接」会被误读成连接出了问题。
            if self.vault_cloud_sync_enabled() {
                rows.push(self.vault_notify_status_row());
            }
        } else {
            rows.push(self.vault_action_row(
                "settings_view.account.vault_unlock",
                VaultDialog::Unlock,
                cx,
            ));
        }

        // 云同步开关独立成行，不随 E2EE 是否启用而出现：它是「把数据上云」
        // 这一步的入口，隐藏会让用户以为这个能力不存在。点击后的分派
        // 在 `vault_cloud_sync_row` 内按订阅与门禁状态决定。
        rows.push(self.vault_cloud_sync_row(cx));

        // 「重置保险箱」只在已启用时出现：保险箱没启用时没有可重置的东西，
        // 给一个清空入口只会让人以为点下去有东西会被删。
        //
        // 入口独立成行而不是并进操作行：它是破坏性操作，与「改密」这种
        // 可逆操作并排会让两个按钮的重量一样，用户容易误点。
        if enabled {
            rows.push(self.vault_reset_row(cx));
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

    /// 云端变更通知通道的状态行。
    ///
    /// 左侧是标签，右侧是状态徽标，徽标文字就是原因本身：连不上时用户要
    /// 能直接看到「令牌失效」还是「服务端不可达」，而不是只看到「未连接」
    /// 再自己去猜。
    ///
    /// 通道没在跑时显示「未连接」：它与「连接失败」是两件事，失败的原因在
    /// 通道跑起来之后才有。
    fn vault_notify_status_row(&self) -> AnyElement {
        let status = self.vault_notify.status;
        let color = match status {
            Some(taim_member::backend::notification::NotificationStatus::Connected) => 0x22c55e,
            Some(taim_member::backend::notification::NotificationStatus::Connecting) => {
                self.tokens.ui.text_muted
            }
            Some(taim_member::backend::notification::NotificationStatus::Failed(_)) => 0xef4444,
            None => self.tokens.ui.text_muted,
        };
        let label = div()
            .flex_none()
            .max_w_full()
            .truncate()
            .text_size(px(self.tokens.metrics.ui_text_sm))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(rgb(self.tokens.ui.text))
            .child(
                self.i18n
                    .t("settings_view.account.vault_notify_label")
                    .to_string(),
            )
            .into_any_element();
        // 徽标文字就是状态本身：失败时它直接给出原因。
        let badge_text = match status {
            Some(status) => {
                let key = super::super::vault_notify::status_label_key(status);
                self.i18n.t(key).to_string()
            }
            None => self
                .i18n
                .t("settings_view.account.vault_notify_disconnected")
                .to_string(),
        };
        let trailing = div()
            .flex_none()
            .child(self.text_badge(badge_text, color))
            .into_any_element();
        account_action_row_layout(self.tokens.metrics.settings_row_gap, label, vec![trailing])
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

    /// 加密状态查询失败后的重试行。
    ///
    /// 查询失败是可恢复的：网络抖一下就会失败，用户需要一条能自己走完
    /// 的路，而不是只能等下次启动。门禁此时不挡住应用，重试入口放在设置
    /// 页就够了。
    fn vault_retry_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = self.help_outline_button_with_disabled(
            self.i18n.t("settings_view.account.vault_retry").to_string(),
            LucideIcon::RefreshCw,
            self.vault_gate.pending,
            move |this, _event, _window, cx| {
                this.refresh_vault_gate(cx);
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

    /// 「重置保险箱」的入口行。
    ///
    /// 破坏性入口独立成行并靠左：与「改密」这类可逆操作并排会让两个
    /// 按钮的视觉重量一样，用户容易误点。形态复用既有的
    /// `help_outline_button_with_disabled`，与同卡其它入口一致。
    ///
    /// 入口只在已启用时出现（见 `vault_card`）：没有保险箱可重置时，
    /// 一个清空入口只会让人以为点下去有东西会被删。
    fn vault_reset_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = self.help_outline_button_with_disabled(
            self.i18n.t("settings_view.account.vault_reset").to_string(),
            LucideIcon::AlertTriangle,
            self.vault_gate.pending,
            |this, _event, _window, cx| {
                this.begin_vault_reset(cx);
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
    /// 勾选状态显示为「订阅有效 且 用户此前开了」：订阅失效不是用户做出的
    /// 选择，持久化的「开」要留着（续订后自动恢复就是靠它），但显示成
    /// 「打开」会与置灰状态自相矛盾。
    ///
    /// 未订阅时开关可点：置灰的开关点了没有任何反馈，与隐藏无异；
    /// 可点的开关能直接接到订阅付费墙。
    fn vault_cloud_sync_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let subscribed = self.payment.has_active_subscription();
        // 显示状态与持久值分开：订阅失效不是用户做出的选择，持久值要留着
        // （续订后自动恢复为打开靠的就是它），但显示层不能出现「已打开却
        // 置灰」的自相矛盾组合。
        let shown_enabled = VaultSettings::cloud_sync_shown_enabled(
            self.vault_cloud_sync_enabled(),
            subscribed,
        );
        let hint_key = if subscribed {
            "settings_view.account.vault_cloud_sync_hint"
        } else {
            "settings_view.account.vault_sync_subscription_required"
        };
        let mut control = checkbox_with(
            &self.tokens,
            "settings_view.account.vault_cloud_sync_label".to_owned(),
            String::new(),
            shown_enabled,
            CheckboxOptions {
                focused: false,
                disabled: false,
            },
        );
        control = control.on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _event, _window, cx| {
                this.handle_vault_cloud_sync_click(cx);
                cx.stop_propagation();
            }),
        );
        // 页脚落在提示文案下面：状态是对那句话的限定，紧跟在它下面读起来
        // 才是「说明 + 现状」的两段式，而不是两个并列的标签。
        self.setting_row_with_footer(
            "settings_view.account.vault_cloud_sync_label",
            hint_key,
            Some(self.vault_cloud_sync_status_row()),
            control.into_any_element(),
            cx,
        )
    }

    /// 云同步的真实生效状态。
    ///
    /// 单独一块而不是并进开关的勾选状态：勾选只表达「用户打开过开关」，
    /// 而这一块表达「数据此刻确实在同步」。两者会分开——订阅失效时勾选
    /// 显示为关闭而数据确实没在同步，混在一处用户只能靠猜。
    ///
    /// 缺的条件**逐条列出**而不是只报一条：三个条件是同时成立的关系，
    /// 只报一条会让用户以为补上那一条就够了，补完发现还是不同步，又要
    /// 回来找剩下的原因。
    fn vault_cloud_sync_status_row(&self) -> AnyElement {
        let state = self.vault_cloud_sync_state();
        if state.is_active() {
            return self.vault_cloud_sync_status_line(
                self.tokens.ui.success,
                "settings_view.account.vault_sync_status_active",
                None,
            );
        }
        // 标题只说「没在同步」，具体缺什么由下面逐条说明：标题给结论，
        // 条目给原因，两者的职责不能混在一句里。
        let mut children = vec![self.vault_cloud_sync_status_line(
            self.tokens.ui.error,
            "settings_view.account.vault_sync_status_inactive",
            None,
        )];
        if state.subscription_required {
            children.push(self.vault_cloud_sync_status_line(
                self.tokens.ui.error,
                "settings_view.account.vault_sync_status_subscription_required",
                Some("settings_view.account.vault_sync_reason_subscription"),
            ));
        }
        if state.password_required {
            children.push(self.vault_cloud_sync_status_line(
                self.tokens.ui.error,
                "settings_view.account.vault_sync_status_password_required",
                Some("settings_view.account.vault_sync_reason_password"),
            ));
        }
        if state.toggle_off {
            children.push(self.vault_cloud_sync_status_line(
                self.tokens.ui.error,
                "settings_view.account.vault_sync_status_toggle_off",
                Some("settings_view.account.vault_sync_reason_toggle"),
            ));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(children)
            .into_any_element()
    }

    /// 状态行：圆点 + 文案，可带一条补充说明。
    ///
    /// 补充说明排在主文案下面，同属这一条原因：它是「缺什么」的补充，
    /// 不是新的一级条目，平级排列会把「没在同步」和「缺什么」读成两组
    /// 并列的事实。
    fn vault_cloud_sync_status_line(
        &self,
        dot_color: u32,
        text_key: &str,
        detail_key: Option<&str>,
    ) -> AnyElement {
        let text = div()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(self.i18n.t(text_key).to_string()),
            )
            .child(
                detail_key
                    .map(|key| {
                        div()
                            .text_size(px(self.tokens.metrics.ui_text_xs))
                            .text_color(rgb(self.tokens.ui.text_muted))
                            .child(self.i18n.t(key).to_string())
                            .into_any_element()
                    })
                    .unwrap_or_else(|| div().into_any_element()),
            );
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(6.0))
            .child(
                div()
                    .flex_none()
                    .size(px(7.0))
                    .rounded_full()
                    .bg(rgb(dot_color)),
            )
            .child(text)
            .into_any_element()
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

    /// AI 额度包的购买入口。
    ///
    /// AI 包是一次性商品，与订阅是两条独立的产品线，因此入口留在用量卡：
    /// 用户在这里看到额度不足，顺手买包；把它挪到订阅卡会让「买包」看起来
    /// 像是订阅的一部分。
    ///
    /// 入口只给一个「购买」按钮，不逐个列出额度包：额度包的选择（买多少）
    /// 属于付费墙的内容——付费墙是 App Store 审核要求的购买入口形态，
    /// 档位、价格与权益要在那里面并排展示。账号页只负责把用户送到那里。
    ///
    /// 这个入口只开额度包那条产品线：额度不足时先看到订阅档位，用户会以为
    /// 必须续订才能用 AI，而额度包同样能解决。
    ///
    /// 恢复购买不在这里：一次性商品在苹果侧按消耗型申报，
    /// 不出现在 `currentEntitlements`，恢复不了它们；它恢复的只有订阅。
    ///
    /// 未登录时不可用：没有会员身份就没有 `appAccountToken`，
    /// 购买会产生无归属的交易。
    ///
    /// AI 包入口在非商店形态下不渲染：那里没有 StoreKit，
    /// 按钮点下去必然失败。
    fn balance_actions_row(&mut self, signed_in: bool, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.payment.operation.is_some();
        let disabled = !signed_in || busy;
        let mut buttons: Vec<AnyElement> = Vec::new();
        if self.can_purchase_on_this_build() {
            let button = self.help_outline_button_with_disabled(
                self.i18n.t("settings_view.account.ai_pack_buy_entry").to_string(),
                LucideIcon::Zap,
                disabled,
                |this, _, _, cx| this.open_payment_panel(PaywallProductLine::AiPack, cx),
                cx,
            );
            buttons.push(div().flex_none().child(button).into_any_element());
        }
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

/// 订阅周期行：左侧标签，右侧起止时间。
///
/// 不复用账号卡的「标签: 值」行：那个行的值列定宽 96px 并截断，
/// 周期区间放不下会被截成半截时间。
fn subscription_period_row_layout(
    row_gap: f32,
    text_size: f32,
    label: String,
    value: String,
    label_color: u32,
    value_color: u32,
) -> AnyElement {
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
        .child(
            div()
                .flex_none()
                .text_size(px(text_size))
                .text_color(rgb(value_color))
                .text_align(gpui::TextAlign::Right)
                .child(value),
        )
        .into_any_element()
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

/// 批次当前是否仍然可用。
///
/// 与服务端的可用余额查询同口径：状态必须是 `ACTIVE`，且要么永不过期，
/// 要么到期时间还在将来。只看状态会漏掉「已过期但定时任务还没改写状态」
/// 的那段时间。
fn grant_is_usable(grant: &taim_member::BalanceGrantPayload, now_millis: i64) -> bool {
    grant.status.eq_ignore_ascii_case("ACTIVE")
        && grant
            .expires_at
            .is_none_or(|expires_at| expires_at > now_millis)
}

/// 额度批次的来源分组。
///
/// 三条额度线彼此独立：订阅每个周期发放、AI 包单独购买、注册赠送。
/// 平铺在一列里时用户分不清看到的是哪一条，因此按来源分组呈现。
///
/// `Other` 承接后端新增的来源类型：来源枚举会演进，未知类型归到这里
/// 而不是被静默丢弃，否则用户会看不到自己实际持有的额度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GrantSourceGroup {
    Subscription,
    OneTime,
    Registration,
    Other,
}

impl GrantSourceGroup {
    /// 分组顺序即呈现顺序：订阅额度在最前，因为它随订阅周期滚动，
    /// 是用户最常看的那条线。
    fn all() -> [GrantSourceGroup; 4] {
        [
            GrantSourceGroup::Subscription,
            GrantSourceGroup::OneTime,
            GrantSourceGroup::Registration,
            GrantSourceGroup::Other,
        ]
    }

    /// 分组标题的 i18n 键。
    fn label_key(self) -> &'static str {
        match self {
            GrantSourceGroup::Subscription => {
                "settings_view.account.grant_group_subscription"
            }
            GrantSourceGroup::OneTime => "settings_view.account.grant_group_one_time",
            GrantSourceGroup::Registration => {
                "settings_view.account.grant_group_registration"
            }
            GrantSourceGroup::Other => "settings_view.account.grant_group_other",
        }
    }
}

/// 一条批次属于哪个分组。
///
/// 来源类型取自服务端的 `ai_balance_grant.source_type`：
/// `SUBSCRIPTION` / `PERMANENT` / `REGISTRATION`。
/// 未知来源归到 `Other`，不静默丢弃。
fn grant_source_group(source_type: &str) -> GrantSourceGroup {
    match source_type {
        "SUBSCRIPTION" => GrantSourceGroup::Subscription,
        "PERMANENT" | "ONE_TIME" => GrantSourceGroup::OneTime,
        "REGISTRATION" => GrantSourceGroup::Registration,
        _ => GrantSourceGroup::Other,
    }
}

/// 把 UTC epoch 毫秒格式化成用户本地时间，带时分秒。
///
/// 后端给的是 UTC epoch 毫秒；到期时间是用户本地时间轴上的一个时刻，
/// 因此先换到本地时区再格式化。带时分秒是必要的：额度按秒级到期，
/// 只显示日期会让用户看不出额度是否已经归零。
fn format_grant_expiry(expires_at_millis: i64) -> String {
    format_local_datetime(expires_at_millis)
}

/// 把 UTC epoch 毫秒按本地时区格式化。
///
/// 订阅周期与额度到期都是用户本地时间轴上的时刻，因此都按本地时区呈现。
/// 时间戳越界时回落占位符，不崩也不显示 1970。
fn format_local_datetime(timestamp_millis: i64) -> String {
    let Some(datetime) = chrono::DateTime::from_timestamp_millis(timestamp_millis) else {
        return ACCOUNT_VALUE_PLACEHOLDER.to_string();
    };
    datetime
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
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
    use rust_decimal::Decimal;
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

    /// 额度批次夹具。
    fn grant(status: &str, expires_at: Option<i64>) -> taim_member::BalanceGrantPayload {
        taim_member::BalanceGrantPayload {
            id: 1,
            currency: "CNY".to_string(),
            source_type: "SUBSCRIPTION".to_string(),
            product_key: String::new(),
            grant_amount: Decimal::from(100),
            used_amount: Decimal::ZERO,
            remaining_amount: Decimal::from(100),
            expires_at,
            status: status.to_string(),
            create_time: None,
            used_percent: None,
        }
    }

    #[test]
    fn an_expired_but_still_active_grant_is_not_shown_as_current_quota() {
        // 服务端的到期任务每 10 分钟才把过期批次改写为 EXPIRED,
        // 在它跑到之前状态仍是 ACTIVE。只看状态会让用户看到一条已经归零的额度行。
        let now = 1_000_000i64;
        let expired_but_active = grant("ACTIVE", Some(now - 1));
        assert!(
            !grant_is_usable(&expired_but_active, now),
            "已过期但状态仍是 ACTIVE 的批次不能算作生效中"
        );

        let active = grant("ACTIVE", Some(now + 1));
        assert!(
            grant_is_usable(&active, now),
            "到期时间在将来的批次必须算作生效中"
        );
    }

    #[test]
    fn a_grant_without_expiry_is_usable_and_a_non_active_grant_is_not() {
        let now = 1_000_000i64;
        assert!(
            grant_is_usable(&grant("ACTIVE", None), now),
            "永不到期的批次必须一直算作生效中"
        );
        assert!(
            !grant_is_usable(&grant("EXPIRED", None), now),
            "已过期状态的批次不能算作生效中"
        );
        assert!(
            !grant_is_usable(&grant("REVOKED", None), now),
            "已回收状态的批次不能算作生效中"
        );
    }

    #[test]
    fn the_grant_expiry_is_rendered_in_local_time_with_seconds() {
        // 后端给的是 UTC epoch 毫秒,展示必须换到本地时区。
        // 断言用本地时区独立算出期望值:验证的是"换算到本地"与"带时分秒",
        // 而不是把被测实现的输出原样抄回来。
        let expires_at = 1_792_078_432_123i64;
        let expected = chrono::DateTime::from_timestamp_millis(expires_at)
            .expect("毫秒时间戳必须可解析")
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        assert_eq!(format_grant_expiry(expires_at), expected);
        // 时分秒必须在:额度按秒级到期,只显示日期看不出额度是否已归零。
        assert!(
            expected.contains(':'),
            "到期时间必须带时分秒,实际输出: {expected}"
        );
    }

    #[test]
    fn an_unparsable_grant_expiry_falls_back_to_the_placeholder() {
        assert_eq!(
            format_grant_expiry(i64::MAX),
            ACCOUNT_VALUE_PLACEHOLDER,
            "越界时间戳必须回落占位符,不能崩"
        );
    }

    /// 三条额度线各自归到自己的分组。
    ///
    /// 分组错位会让用户把订阅额度当成自己买的额度包，
    /// 因此每种来源都要有独立断言。
    #[test]
    fn every_grant_source_lands_in_its_own_group() {
        assert_eq!(
            grant_source_group("SUBSCRIPTION"),
            GrantSourceGroup::Subscription
        );
        assert_eq!(
            grant_source_group("PERMANENT"),
            GrantSourceGroup::OneTime,
            "一次性商品的后端枚举名是 PERMANENT，与 ONE_TIME 是同一个来源"
        );
        assert_eq!(
            grant_source_group("ONE_TIME"),
            GrantSourceGroup::OneTime
        );
        assert_eq!(
            grant_source_group("REGISTRATION"),
            GrantSourceGroup::Registration
        );
    }

    #[test]
    fn an_unknown_grant_source_falls_into_the_other_group() {
        // 后端新增来源类型时，客户端不能把它静默丢掉：
        // 丢掉会让用户看不到自己实际持有的额度。
        assert_eq!(grant_source_group("SOMETHING_NEW"), GrantSourceGroup::Other);
    }

    #[test]
    fn the_group_order_puts_the_subscription_quota_first() {
        // 订阅额度随周期滚动，是用户最常看的那条线，必须排在最前。
        let groups = GrantSourceGroup::all();
        assert_eq!(groups[0], GrantSourceGroup::Subscription);
        assert_eq!(
            groups.iter().filter(|group| **group == GrantSourceGroup::Subscription).count(),
            1,
            "同一个分组不能出现两次，否则同一批额度会被渲染两遍"
        );
    }

    #[test]
    fn every_group_has_its_own_label_key() {
        // 分组标题是给人看的，不同分组不能共用同一个键位，
        // 否则页面上会出现两个同名分组。
        let mut keys: Vec<&str> = GrantSourceGroup::all()
            .iter()
            .map(|group| group.label_key())
            .collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count, "分组标题键位不能重复");
    }

    #[test]
    fn the_subscription_period_is_rendered_in_local_time() {
        // 订阅周期边界是用户本地时间轴上的时刻，必须按本地时区呈现。
        let start = 1_792_078_432_123i64;
        let end = 1_795_000_000_000i64;
        assert_eq!(
            format_local_datetime(start),
            chrono::DateTime::from_timestamp_millis(start)
                .expect("毫秒时间戳必须可解析")
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        );
        assert_ne!(
            format_local_datetime(start),
            format_local_datetime(end),
            "两个不同的周期边界不能格式化成同一个字符串"
        );
    }

    #[test]
    fn an_unparsable_subscription_boundary_falls_back_to_the_placeholder() {
        assert_eq!(
            format_local_datetime(i64::MAX),
            ACCOUNT_VALUE_PLACEHOLDER,
            "越界时间戳必须回落占位符,不能崩"
        );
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
