// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 加密列的工作区级编排。
//!
//! 这一层把三件事接在一起：`e2ee-vault` 的协议能力、平台钥匙串的缓存、
//! 以及工作区的门禁状态。职责边界：
//!
//! - `e2ee-vault` 提供加密原语与云端 vault 协议，不认识业务领域类型；
//! - 本模块决定**什么时候**查状态、什么时候要求口令、什么时候落盘；
//! - 渲染在 [`super::vault_gate`] 描述的状态上做。
//!
//! 门禁的三条入口（登录后、冷启动恢复后、解锁后钥匙串缺失）都汇到
//! [`WorkspaceApp::refresh_vault_gate`]，避免每条路径各写一遍判定。

use super::*;
use e2ee_vault::error::VaultError;
use e2ee_vault::{VaultClient, VaultConfig, VaultKeychain, VaultStatus};
use oxideterm_connections::VaultBackend;
use oxideterm_gpui_settings_view::SettingsInput;
use zeroize::Zeroize;

use super::vault_gate::{VaultDialog, VaultGateStage, VaultResetStage};
use super::vault_notify::NotificationAction;
use super::vault_sync::{
    self, VaultSyncFailure, VaultSyncFailureDisposition, VaultSyncOutcome, VaultSyncRunner,
};
use crate::workspace::payment::PaywallProductLine;
use oxideterm_workspace::delivery::ActiveDeliveryWake;

/// 当前登录账号的用户编号。
///
/// 钥匙串的三项都以它为键，所以整个会话内必须持有：登出时拿不到它就
/// 无法确定该删哪三项。
pub(in crate::workspace) type VaultUserId = i64;

/// 门禁查询的结果。
enum VaultGateResolution {
    /// vault 已初始化，钥匙串里有数据密钥：直接放行。
    Ready,
    /// vault 未初始化：必须设置加密口令。
    NeedsSetup,
    /// vault 已初始化，但钥匙串没有数据密钥：需要解锁。
    NeedsUnlock,
}

/// 构造 vault 客户端。
///
/// 端点 URL 由 [`VaultConfig`] 自持：它只依赖部署档位，不依赖会员登录配置，
/// 这样 `e2ee-vault` 不必依赖 `taim-member`。
///
/// HTTP 层复用进程期的那一个连接池：认证中间件每次请求都从 `token-store`
/// 取令牌，所以令牌轮换不需要重建客户端，另建连接池只会浪费资源。
///
/// 客户端是进程期唯一的一份：vault 的请求都要在 Tokio 上驱动，而 Tokio 任务
/// 要求 future 为 `Send + 'static`，持有自有数据的客户端无法满足这个约束。
fn vault_client() -> Option<&'static VaultClient> {
    let config = base_config::ApiProfile::for_env(base_config::TaimEnv::from_env().ok()?);
    let http = process_runtime::api_client();
    Some(e2ee_vault::runtime::install_vault_client(VaultClient::new(
        http.clone(),
        VaultConfig::new(config),
    )))
}

/// 判定门禁该走哪条路径。
///
/// 先看服务端状态，再看本地钥匙串：只有服务端已初始化且本地缓存齐全，
/// 才算就绪。服务端未初始化时**不能**因为钥匙串里有残留就放行——那可能
/// 是上一个账号遗留的缓存。
fn resolve_gate(
    status: VaultStatus,
    keychain: &VaultKeychain,
    user_id: VaultUserId,
) -> VaultGateResolution {
    if status != VaultStatus::Initialized {
        return VaultGateResolution::NeedsSetup;
    }
    match keychain.load_encryption_key(user_id) {
        Ok(Some(_)) => VaultGateResolution::Ready,
        // 钥匙串读不出来与没有缓存都要求用户解锁：读失败时静默放行等于
        // 把「读不到密钥」当成「不需要密钥」。
        Ok(None) | Err(_) => VaultGateResolution::NeedsUnlock,
    }
}

/// 把解锁结果写进钥匙串的三项。
///
/// 三项必须一起写：`encrypted_private_key` 缺了 nonce 就解不开，而只写
/// 其一会让缓存处于半可用状态——比不写更难排查。
fn store_unlocked_vault(
    keychain: &VaultKeychain,
    user_id: VaultUserId,
    unlocked: &e2ee_vault::UnlockedVault,
) -> Result<(), VaultError> {
    keychain.store_encryption_key(user_id, &unlocked.encryption_key)?;
    keychain.store_encrypted_private_key(
        user_id,
        &unlocked.encrypted_private_key,
        &unlocked.nonce,
    )?;
    Ok(())
}

/// 把服务端错误翻译成门禁阶段。
///
/// 「未初始化」与「已初始化」是两个方向相反的事实，必须分开：前者要去设
/// 口令，后者要去解锁。
fn stage_for_error(error: &VaultError) -> VaultGateStage {
    match error {
        VaultError::NotInitialized => VaultGateStage::RequireSetup,
        VaultError::AlreadyInitialized => VaultGateStage::RequireUnlock,
        _ => VaultGateStage::Failed,
    }
}

/// 把重置保险箱的服务端错误翻译成用户可见的提示键。
///
/// 三类失败的处置完全不同，必须分开：确认短语不匹配说明请求体被改动，
/// 身份层复核没过说明会话不够新鲜，两者都要用户重新走一遍流程；版本冲突
/// 说明云端状态已经变了，要重新同步后再来。
fn vault_reset_error_key(error: &VaultError) -> String {
    match error {
        VaultError::ResetConfirmationMismatch(_) => {
            "settings_view.account.vault_reset_confirmation_mismatch".to_string()
        }
        VaultError::ResetReauthRequired(_) => {
            "settings_view.account.vault_reset_reauth_failed".to_string()
        }
        VaultError::VersionConflict(_) => {
            "settings_view.account.vault_reset_version_conflict".to_string()
        }
        _ => "settings_view.account.vault_operation_failed".to_string(),
    }
}

/// 订阅状态刷新后要做的联动。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::workspace) enum SubscriptionReaction {
    /// 状态没有变化，不做联动。
    None,
    /// 订阅从无效变为有效，且此前确实读到过状态：用户刚订阅，要告知权益。
    BecameActive,
    /// 首次读到状态就已是有效订阅：只是恢复会话，不是刚订阅。
    ///
    /// 仍然要接上通知通道，但不弹权益提示。
    FirstReadActive,
    /// 订阅从有效变为无效。
    BecameInactive,
}

/// 判定订阅状态刷新后要做哪种联动。
///
/// `had_status` 区分「状态变了」与「首次读到状态」：后者不是变化。
/// 重新登录后订阅本来就有效，首次取数拿到 active 不等于用户刚订阅——
/// 对一个几天前就订过的用户弹「你刚开通了 Pro」是谎报。冷启动恢复会话
/// 同理。
///
/// 失效一侧不受 `had_status` 影响：首次取数就发现订阅已失效时，通知
/// 通道确实不该建立，处置与「刚刚失效」一致。
pub(in crate::workspace) fn subscription_reaction(
    had_status: bool,
    was_active: bool,
    is_active: bool,
) -> SubscriptionReaction {
    if was_active == is_active {
        return SubscriptionReaction::None;
    }
    if !is_active {
        return SubscriptionReaction::BecameInactive;
    }
    if had_status {
        SubscriptionReaction::BecameActive
    } else {
        SubscriptionReaction::FirstReadActive
    }
}

/// 判定云同步的前提条件是否齐备。
///
/// 三个条件是「同时成立」的关系：订阅有效、账号已设置加密口令、本机
/// 已解锁。少任何一个，数据都留在本机。
///
/// 三个条件**全部**求值而不是在第一个不成立处就返回：只报一条会让用户
/// 以为补上那条就够了。
///
/// 口令条件读的是服务端 vault 状态（是否已初始化）而不是本机解锁态：
/// 本机没解锁时钥匙串里没有数据密钥，确实同步不了，但它会在解锁后
/// 自行恢复，报成「未设置口令」是错的。
///
/// 提成纯函数是为了能真正测到「哪种组合齐备」，而不是只能验证构造器
/// 赋值回读。
pub(in crate::workspace) fn cloud_sync_prerequisites_met(
    subscribed: bool,
    vault_initialized: bool,
    unlocked: bool,
) -> bool {
    subscribed && vault_initialized && unlocked
}

impl super::WorkspaceApp {
    /// 取走加密口令输入框当前的值。
    ///
    /// 与应用锁同一处置：口令的副本只在焦点所在的那一处存在，聚焦时把
    /// 值从门禁状态搬进工作区草稿，失焦时搬回去。
    pub(in crate::workspace) fn take_vault_input_value(
        &mut self,
        input: SettingsInput,
    ) -> Option<String> {
        use SettingsInput;
        let target = match input {
            SettingsInput::VaultNewPassword => &mut self.vault_gate.new_password,
            SettingsInput::VaultConfirmPassword => &mut self.vault_gate.confirm_password,
            SettingsInput::VaultUnlockPassword => &mut self.vault_gate.unlock_password,
            SettingsInput::VaultCurrentPassword => &mut self.vault_gate.current_password,
            SettingsInput::VaultResetConfirmation => &mut self.vault_gate.reset_confirmation,
            _ => return None,
        };
        Some(std::mem::take(target))
    }

    /// 把工作区草稿写回加密口令输入框。
    fn replace_vault_input_value(
        &mut self,
        input: SettingsInput,
        value: String,
    ) -> bool {
        use SettingsInput;
        let target = match input {
            SettingsInput::VaultNewPassword => &mut self.vault_gate.new_password,
            SettingsInput::VaultConfirmPassword => &mut self.vault_gate.confirm_password,
            SettingsInput::VaultUnlockPassword => &mut self.vault_gate.unlock_password,
            SettingsInput::VaultCurrentPassword => &mut self.vault_gate.current_password,
            SettingsInput::VaultResetConfirmation => &mut self.vault_gate.reset_confirmation,
            _ => return false,
        };
        // 先擦掉旧副本再写入：否则同一份口令在内存里出现两次。
        target.zeroize();
        *target = value;
        self.vault_gate.error = None;
        true
    }

    /// 把聚焦中的加密口令输入提交回门禁状态。
    pub(in crate::workspace) fn commit_focused_vault_input(&mut self) {
        use SettingsInput;
        let Some(input) = self.focused_settings_input.filter(|input| {
            matches!(
                input,
                SettingsInput::VaultNewPassword
                    | SettingsInput::VaultConfirmPassword
                    | SettingsInput::VaultUnlockPassword
                    | SettingsInput::VaultCurrentPassword
                    | SettingsInput::VaultResetConfirmation
            )
        }) else {
            return;
        };
        let draft = std::mem::take(&mut self.settings_input_draft);
        let _ = self.replace_vault_input_value(input, draft);
        self.focused_settings_input = None;
        self.clear_ime_selection();
    }

    /// 处理门禁上的按键。
    ///
    /// 回车提交当前阶段的动作；其余按键走既有的输入处理，让 IME 合成、
    /// 选区与删除都能用。
    ///
    /// 方向键与编辑快捷键必须走共享的文本输入处理：`handle_settings_input_key`
    /// 只认 escape/enter/退格，方向键落到它那里就被吞掉，光标因此不动。
    /// 应用锁走的是同一套顺序，见 `app_lock.rs` 的 `handle_app_lock_key`。
    pub(in crate::workspace) fn handle_vault_gate_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.defer_active_ime_key(&event.keystroke, window, cx) {
            return;
        }
        let key = event.keystroke.key.as_str();
        match self.vault_gate.stage {
            VaultGateStage::RequireSetup if matches!(key, "enter" | "return") => {
                self.commit_focused_vault_input();
                self.submit_vault_setup(cx);
            }
            VaultGateStage::RequireUnlock if matches!(key, "enter" | "return") => {
                self.commit_focused_vault_input();
                self.submit_vault_unlock(cx);
            }
            VaultGateStage::Failed if matches!(key, "enter" | "return") => {
                self.refresh_vault_gate(cx);
            }
            _ => {
                if self.handle_active_text_input_edit_shortcut(&event.keystroke, cx)
                    || self.handle_active_text_input_delete_selection(&event.keystroke, cx)
                    || self.handle_active_text_input_navigation(&event.keystroke, cx)
                {
                } else {
                    let _ = self.handle_settings_input_key(event, cx);
                }
            }
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    /// 门禁是否挡住进入应用。
    ///
    /// 只对登录用户生效：非登录用户不设口令，数据沿用现有散落机制。
    ///
    /// 只在**结论要求用户动作**时挡住（必须设口令、必须解锁）：这两档
    /// 挡住才守得住「启用 E2EE 的账号必须走完口令流程」。判定中与判定
    /// 失败都不挡——前者是用一段网络等待锁人，后者会让用户永久进不去。
    pub(in crate::workspace) fn vault_gate_blocks_entry(&self) -> bool {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(|account| account.is_signed_in());
        if !signed_in {
            return false;
        }
        !super::vault_gate::vault_gate_allows_entry(self.vault_gate.stage)
    }

    /// 门禁当前占用的输入框。
    ///
    /// 门禁遮罩要独占文本输入：它盖在主窗口上，底层的输入框或终端如果
    /// 同时持有 IME 目标，用户的按键会落到底层去，门禁的输入框就收不到
    /// 字。
    ///
    /// 门禁还没被点击时也要给出目标：否则底层的终端会拿到 IME 目标，
    /// 用户在门禁上打的字跑进了终端。
    pub(in crate::workspace) fn vault_gate_focused_input(&self) -> Option<SettingsInput> {
        if !self.vault_gate_blocks_entry() {
            return None;
        }
        if let Some(input) = self.focused_settings_input.filter(|input| {
            matches!(
                input,
                SettingsInput::VaultNewPassword
                    | SettingsInput::VaultConfirmPassword
                    | SettingsInput::VaultUnlockPassword
            )
        }) {
            return Some(input);
        }
        // 没有聚焦的输入框时按阶段给一个默认目标：设置阶段落在第一个
        // 输入框，解锁阶段落在解锁输入框。
        match self.vault_gate.stage {
            VaultGateStage::RequireSetup => Some(SettingsInput::VaultNewPassword),
            VaultGateStage::RequireUnlock => Some(SettingsInput::VaultUnlockPassword),
            _ => None,
        }
    }

    /// 冷启动时引导加密口令门禁。

    ///
    /// 钥匙串里已有会话时，用户就是登录态，必须同样过门禁——只在新登录
    /// 这条路上把守会留下一条绕过路径。
    ///
    /// 这条路径比登录路径多一步：门禁的判定要按 `user_id` 查钥匙串，而
    /// `user_id` 要等身份取回才知道。所以先取身份，再判定门禁。
    pub(in crate::workspace) fn bootstrap_vault_gate(&mut self, cx: &mut gpui::Context<Self>) {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(|account| account.is_signed_in());
        if !signed_in {
            return;
        }
        self.refresh_account_member(cx);
        self.refresh_vault_gate(cx);
    }

    /// 当前账号的用户编号。
    ///
    /// 优先用工作区已持有的值；没有时从已取回的成员身份里读。
    pub(in crate::workspace) fn vault_user_id(&self) -> Option<VaultUserId> {
        if let Some(user_id) = self.vault_gate.user_id {
            return Some(user_id);
        }
        self.account
            .as_ref()
            .and_then(|account| account.member_info())
            .map(|member| member.id)
    }

    /// 记住当前账号的用户编号。
    ///
    /// 登出清理要用它确定删哪三项钥匙串项，所以必须在会话内一直保留，
    /// 不能等用时才去取——那时身份可能已经取不到了。
    pub(in crate::workspace) fn remember_vault_user_id(&mut self, user_id: VaultUserId) {
        self.vault_gate.user_id = Some(user_id);
    }

    /// 服务端是否已经报告过 vault 状态。
    ///
    /// 写端点要带 `If-Match` 版本号，版本号只在状态查询里带回来。没查过
    /// 状态就没有版本号，此时构造不出合法的写请求——不能凭本地猜测填一个。
    pub(in crate::workspace) fn vault_status_ready(&self) -> bool {
        self.vault_gate.status.is_some()
    }

    /// 重新判定门禁状态。
    ///
    /// 三条入口都调它：登录后、冷启动恢复会话后、账户状态变化后。
    /// 重复调用安全：已有请求在途时直接返回，不叠发。
    pub(in crate::workspace) fn refresh_vault_gate(&mut self, cx: &mut gpui::Context<Self>) {
        if self.vault_gate.pending {
            return;
        }
        let Some(user_id) = self.vault_user_id() else {
            // 拿不到用户编号就查不了钥匙串，也判定不了门禁。此时保持
            // `Undetermined`——门禁不放行，应用停在门禁前而不是绕过去。
            self.vault_gate.stage = VaultGateStage::Undetermined;
            cx.notify();
            return;
        };
        self.vault_gate.user_id = Some(user_id);
        self.vault_gate.stage = VaultGateStage::Checking;
        self.vault_gate.error = None;
        self.vault_gate.pending = true;
        let task = cx.spawn(async move |weak, cx| {
            let Some(client) = vault_client() else {
                let _ = weak.update(cx, |workspace, cx| {
                    workspace.vault_gate.pending = false;
                    workspace.vault_gate.stage = VaultGateStage::Failed;
                    cx.notify();
                });
                return;
            };
            // 请求必须在 Tokio 上驱动：`reqwest` 用 `tokio::time::sleep` 算超时，
            // 在 GPUI 的 executor 上 await 会因没有 Tokio 上下文而 panic。
            let handle = e2ee_vault::runtime::spawn_vault_status(client);
            let result = e2ee_vault::runtime::flatten_join(handle.await);
            let _ = weak.update(cx, |workspace, cx| {
                workspace.vault_gate.pending = false;
                match result {
                    Ok(response) => {
                        let status = response.vault_status;
                        workspace.vault_gate.status = Some(status);
                        workspace.vault_gate.vault_version = response.vault_version;
                        let keychain = VaultKeychain::new();
                        workspace.vault_gate.stage = match resolve_gate(status, &keychain, user_id) {
                            VaultGateResolution::Ready => VaultGateStage::Unlocked,
                            VaultGateResolution::NeedsSetup => {
                                // 该账号已经明确表示过不要再被问：直接放行，
                                // 不弹设置提示。用户在设置页仍可主动启用。
                                if workspace.vault_setup_prompt_dismissed(user_id) {
                                    VaultGateStage::Skipped
                                } else {
                                    VaultGateStage::RequireSetup
                                }
                            }
                            VaultGateResolution::NeedsUnlock => VaultGateStage::RequireUnlock,
                        };
                        // 恢复同步会检查解锁状态，必须先完成门禁赋值再挂载后端。
                        if workspace.vault_gate.stage == VaultGateStage::Unlocked {
                            if let Ok(Some(key)) = keychain.load_encryption_key(user_id) {
                                workspace.activate_vault(&key, cx);
                            }
                        }
                    }
                    Err(error) => {
                        workspace.vault_gate.stage = stage_for_error(&error);
                        workspace.vault_gate.note_operation_failure();
                    }
                }
                cx.notify();
            });
        });
        self.vault_gate_task = Some(task);
    }

    /// 跳过加密口令门禁：用户选择不启用 E2EE。
    ///
    /// 「取消」是本次行为：关掉当前这次提示，不写任何持久标记。下次启动
    /// 照旧弹（除非用户勾了「下次不再弹」）。
    ///
    /// 勾了「下次不再弹」才写标记：那是独立的持久设置，与取消本身无关。
    pub(in crate::workspace) fn dismiss_vault_setup_prompt(&mut self, cx: &mut gpui::Context<Self>) {
        if self.vault_gate.dismiss_setup_prompt_checked
            && let Some(user_id) = self.vault_user_id()
        {
            // 标记按账号维度存：账号 A 勾过不该替账号 B 吞掉提醒。
            self.settings_store
                .settings_mut()
                .vault
                .dismiss_setup_prompt(user_id);
            if let Err(error) = self.settings_store.save() {
                // 写不下去只影响「下次还弹」：本次仍然跳过。
                eprintln!("failed to persist the vault setup prompt preference: {error}");
            }
        }
        self.vault_gate.stage = VaultGateStage::Skipped;
        // 口令输入框里的内容不留存：用户没打算设，内存里不该有它。
        self.vault_gate.new_password.zeroize();
        self.vault_gate.new_password.clear();
        self.vault_gate.confirm_password.zeroize();
        self.vault_gate.confirm_password.clear();
        cx.notify();
    }

    /// 跳过解锁提示：用户暂时不解锁，本次会话不持有数据密钥。
    ///
    /// 与跳过设置提示不同：解锁提示**没有**「下次不再弹」——钥匙串缓存
    /// 确实缺失、数据确实读不了，这个提示每次冷启动都成立，写个标记说
    /// 「不再问」只会让用户以为自己的数据还能读。
    pub(in crate::workspace) fn dismiss_vault_unlock_prompt(&mut self, cx: &mut gpui::Context<Self>) {
        self.vault_gate.stage = VaultGateStage::Skipped;
        // 口令输入框里的内容不留存：用户没打算解锁，内存里不该有它。
        self.vault_gate.unlock_password.zeroize();
        self.vault_gate.unlock_password.clear();
        cx.notify();
    }

    /// 切换「下次不再弹」勾选框。
    ///
    /// 勾选状态只存在于门禁状态里，直到用户点取消时才写进设置——否则
    /// 用户只是看了一眼勾选框就被记成「不再打扰」。
    pub(in crate::workspace) fn toggle_vault_setup_prompt_dismissal(&mut self, cx: &mut gpui::Context<Self>) {
        self.vault_gate.dismiss_setup_prompt_checked = !self.vault_gate.dismiss_setup_prompt_checked;
        cx.notify();
    }

    /// 该账号是否已经被明确要求不要再弹设置提示。
    ///
    /// 已勾选过的账号不再主动弹设置提示——但用户在设置页仍能主动启用
    /// E2EE，入口始终在。
    ///
    /// 账号编号由调用方传入：判定发生在异步回调里，那里的 `user_id` 是
    /// 发起请求时捕获的，重新读当前状态可能拿到另一个账号的值。
    pub(in crate::workspace) fn vault_setup_prompt_dismissed(&self, user_id: VaultUserId) -> bool {
        self.settings_store
            .settings()
            .vault
            .setup_prompt_dismissed(user_id)
    }

    /// 打开设置页的加密口令对话框。
    ///
    /// 打开时先清掉上一个对话框留下的口令：对话框之间不该共享用户输入
    /// 的密文。
    pub(in crate::workspace) fn open_vault_dialog(
        &mut self,
        dialog: VaultDialog,
        cx: &mut gpui::Context<Self>,
    ) {
        self.vault_gate.new_password.zeroize();
        self.vault_gate.new_password.clear();
        self.vault_gate.confirm_password.zeroize();
        self.vault_gate.confirm_password.clear();
        self.vault_gate.unlock_password.zeroize();
        self.vault_gate.unlock_password.clear();
        self.vault_gate.current_password.zeroize();
        self.vault_gate.current_password.clear();
        self.vault_gate.error = None;
        self.vault_gate.dialog = Some(dialog);
        cx.notify();
    }

    /// 关闭设置页的加密口令对话框。
    ///
    /// 关闭时把输入框里的口令一并清掉：用户没提交的密文不该留在内存里。
    pub(in crate::workspace) fn close_vault_dialog(&mut self, cx: &mut gpui::Context<Self>) {
        self.vault_gate.dialog = None;
        self.vault_gate.new_password.zeroize();
        self.vault_gate.new_password.clear();
        self.vault_gate.confirm_password.zeroize();
        self.vault_gate.confirm_password.clear();
        self.vault_gate.unlock_password.zeroize();
        self.vault_gate.unlock_password.clear();
        self.vault_gate.current_password.zeroize();
        self.vault_gate.current_password.clear();
        self.vault_gate.error = None;
        cx.notify();
    }

    /// 该账号是否已开启云端同步。
    ///
    /// 未登录时取不到账号编号，一律按「未开启」处置：没有账号就没有
    /// 保险箱，也就没有可同步的东西。
    pub(in crate::workspace) fn vault_cloud_sync_enabled(&self) -> bool {
        let Some(user_id) = self.vault_user_id() else {
            return false;
        };
        self.settings_store
            .settings()
            .vault
            .cloud_sync_enabled(user_id)
    }

    /// 判定云同步此刻是否真正生效。
    ///
    /// 真正上云要三个条件同时成立：订阅有效、账号已设置加密口令、用户
    /// 打开了开关。少任何一个，数据都留在本机——但界面此前只显示开关的
    /// 勾选状态，用户看不出「勾上了却没在同步」。
    ///
    /// 三个条件**全部**求值而不是在第一个不成立处就返回：三个条件是「同时
    /// 成立」的关系，只报一条会让用户以为补上那条就够了。
    pub(in crate::workspace) fn vault_cloud_sync_active(&self) -> bool {
        self.vault_cloud_sync_ready() && self.vault_cloud_sync_enabled()
    }

    /// 处理云同步开关的点击。
    ///
    /// 顺序是「先勾上，再引导」：开关是用户自己做的一个选择，订阅与加密
    /// 口令只是它生效的前提条件。三件事是三件不同的事，用户勾了开关就是
    /// 勾了，不该因为前提没就绪就当用户没勾过——那样用户会以为刚才那下
    /// 没点上，只能再点一次。
    ///
    /// 因此这里先把意图记下来并落盘，再按缺什么引导：缺订阅弹付费墙，
    /// 缺口令弹设置口令对话框，本机没数据密钥弹解锁对话框。
    ///
    /// 未订阅时弹付费墙而不是拒绝：云同步是 Pro 权益，把转化路径接在
    /// 用户表达意图的那一刻，比让用户自己找到订阅入口更直接。
    pub(in crate::workspace) fn handle_vault_cloud_sync_click(&mut self, cx: &mut gpui::Context<Self>) {
        // 关掉是纯粹的关闭：没有任何前提要补，直接落盘并停掉与云端的交互。
        if self.vault_cloud_sync_enabled() {
            self.set_vault_cloud_sync_enabled(false, cx);
            return;
        }
        // 勾上：先把用户的选择记下来。这一步必须先做完——它是用户表达
        // 的意思，后面的引导只是补前提。
        self.set_vault_cloud_sync_enabled(true, cx);

        if !self.payment.has_active_subscription() {
            self.open_payment_panel(PaywallProductLine::Subscription, cx);
            return;
        }
        let initialized = self
            .vault_gate
            .status
            .is_some_and(|status| matches!(status, VaultStatus::Initialized));
        if !initialized {
            // 还没设口令就先去设：口令对话框的输入框依赖设置页可见才能
            // 接收键盘与输入法输入，这里从设置页上下文打开，输入是可用的。
            //
            // 「勾上」的意图在点开关时就记下了：口令补齐后兑现成真的在
            // 同步，不需要另存一个待办标记。
            self.open_vault_dialog(VaultDialog::Setup, cx);
            return;
        }
        if self.vault_gate.stage != VaultGateStage::Unlocked {
            self.open_vault_dialog(VaultDialog::Unlock, cx);
        }
    }

    /// 把云同步开关置成指定状态。
    ///
    /// 落盘与「实际开始上云」是两步：意图先记下来，能不能同步另判。
    /// 前提条件没就绪时只记意图，不发起同步——服务端会拒写，提前上传
    /// 只会得到一串无意义的失败。
    fn set_vault_cloud_sync_enabled(&mut self, enabled: bool, cx: &mut gpui::Context<Self>) {
        let Some(user_id) = self.vault_user_id() else {
            return;
        };
        self.settings_store
            .settings_mut()
            .vault
            .set_cloud_sync_enabled(user_id, enabled);
        if let Err(error) = self.settings_store.save() {
            // 写不下去时本次仍按新值生效，但下次启动会回到旧值——如实告知，
            // 不能让用户以为开关已经记住了。
            eprintln!("failed to persist the vault cloud sync preference: {error}");
        }
        if enabled {
            self.resume_vault_cloud_sync_if_intended(cx);
        } else {
            // 关掉开关的语义是「不与云端有任何交互」：通知连接与探测都必须
            // 停掉，否则关掉之后连接会被重连重新拉起来。
            self.stop_vault_notify();
        }
        cx.notify();
    }

    /// 云同步的前提条件是否齐备。
    ///
    /// 订阅与本机数据密钥缺一不可：服务端只认订阅，本机没有数据密钥就
    /// 解不开自己的记录。两者齐了才是「勾上就真的在同步」。
    pub(in crate::workspace) fn vault_cloud_sync_ready(&self) -> bool {
        cloud_sync_prerequisites_met(
            self.payment.has_active_subscription(),
            self.vault_gate
                .status
                .is_some_and(|status| matches!(status, VaultStatus::Initialized)),
            self.vault_gate.stage == VaultGateStage::Unlocked,
        )
    }

    /// 前提补齐后把「勾上」这个意图兑现成真的在同步。
    ///
    /// 用户可以先勾开关、再补订阅或口令；补完的那一刻意图就该落地，
    /// 不该让用户再点一次开关，也不会因为他勾得早就丢掉这个选择。
    ///
    /// 意图没勾上时不做什么：用户没勾就不该替他上云。
    pub(in crate::workspace) fn resume_vault_cloud_sync_if_intended(
        &mut self,
        cx: &mut gpui::Context<Self>,
    ) {
        if !self.vault_cloud_sync_enabled() {
            return;
        }
        if !self.vault_cloud_sync_ready() {
            return;
        }
        self.start_vault_sync_now(cx);
        self.start_vault_notify(cx);
    }

    /// 立刻做一次云端同步。
    ///
    /// 只在已经挂着 vault 后端时才做：没有后端就没有可同步的记录。
    ///
    /// 同步进行中时只记「期间有新触发」，不并发跑第二次：两次同步会拿同一
    /// 份 `vault_version` 写，后写的必然版本冲突。
    pub(in crate::workspace) fn start_vault_sync_now(&mut self, cx: &mut gpui::Context<Self>) {
        if !self.vault_cloud_sync_active() {
            return;
        }
        if self.vault_sync_task.is_some() {
            self.vault_sync_pending = true;
            return;
        }
        let Some(backend) = self.connection_store.vault_backend() else {
            return;
        };
        self.start_vault_sync(backend, cx);
    }

    /// 本地变更触发一次云端同步。
    ///
    /// 云端探测只看云端版本号，发现不了本地刚写入的记录——本地新增主机
    /// 不改变云端版本号，探测永远判为「无变化」。这条触发是本地变更唯一
    /// 的上传路径。
    ///
    /// 去抖窗口把一次保存里的多条记录写入与用户的连续编辑合并成一次同步。
    /// 窗口从第一次变更起算，不因后续变更重置。
    pub(in crate::workspace) fn schedule_vault_sync_on_local_change(
        &mut self,
        cx: &mut gpui::Context<Self>,
    ) {
        // 前置检查与其它触发器一致：开关没开或后端没挂载时不得发起任何
        // vault 网络请求。
        if !self.vault_cloud_sync_enabled() {
            return;
        }
        if self.connection_store.vault_backend().is_none() {
            return;
        }
        // 窗口已在计时：不重置，也不另起一个。窗口长度因此是触发频率的
        // 上界，持续编辑不会让窗口永远不到期。
        if self.vault_notify.local_change_debounce_task.is_some() {
            return;
        }
        let timer = cx
            .background_executor()
            .timer(super::vault_notify::VAULT_LOCAL_CHANGE_DEBOUNCE);
        self.vault_notify.local_change_debounce_task = Some(cx.spawn(async move |weak, cx| {
            timer.await;
            let _ = weak.update(cx, |workspace, cx| {
                workspace.vault_notify.local_change_debounce_task = None;
                workspace.start_vault_sync_now(cx);
            });
        }));
    }

    /// 启动云端变更通知通道与周期探测。
    ///
    /// 两者都只在**云同步开关打开**且**vault 后端已挂载**时建立：开关关闭时
    /// 不得与云端有任何交互，后端未挂载时没有可同步的内容。
    ///
    /// 通道跑在进程期 Tokio 上：WebSocket 的读写要用 Tokio 定时器，在 GPUI
    /// 的 executor 上 await 会因没有 Tokio 上下文而 panic。
    pub(in crate::workspace) fn start_vault_notify(&mut self, cx: &mut gpui::Context<Self>) {
        if self.vault_notify.task.is_some() {
            return;
        }
        if !self.vault_cloud_sync_enabled() {
            return;
        }
        if self.connection_store.vault_backend().is_none() {
            return;
        }
        let Some(config) = self.account.as_ref().map(|account| account.config()) else {
            return;
        };
        let cancellation = taim_member::backend::notification::NotificationCancellation::new();
        let mut channel = taim_member::backend::notification::NotificationChannel::new(
            config.notification_websocket_url(),
            cancellation.clone(),
        )
        .with_reconnect_policy(
            self.reconnect_base_delay(),
            self.reconnect_max_delay(),
            self.reconnect_max_attempts(),
        );
        // 挂上续期器：通道在握手前确认令牌有效，握手被拒时也能换新令牌重连。
        if let Some(renewal) = taim_member::backend::renewal::installed_renewal() {
            channel = channel.with_renewal(renewal);
        }
        let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel();
        self.vault_notify.cancellation = Some(cancellation);
        // 通道任务挂在 Tokio 上：它要 await WebSocket 的读写与心跳定时器。
        let channel_task = process_runtime::spawn(async move { channel.run(event_tx).await });
        // 事件接收这一侧留在 GPUI 的 executor 上：它只读一个 channel，不碰
        // Tokio 定时器，因此从 GPUI 侧 await 是安全的。
        let task = cx.spawn(async move |weak, cx| {
            let mut receiver = event_rx;
            while let Some(event) = receiver.recv().await {
                let expired = weak
                    .update(cx, |workspace, cx| workspace.handle_vault_notify_event(event, cx))
                    .unwrap_or(true);
                if expired {
                    break;
                }
            }
        });
        self.vault_notify.task = Some(task);
        // 通道任务本身在 Tokio 上跑：它的句柄由 `channel_task` 持有，工作区
        // 释放时靠终止标志把它停下来。
        self.vault_notify.channel_task = Some(channel_task);
        self.start_vault_probe(cx);
    }

    /// 停掉通知通道与周期探测。
    ///
    /// 置位终止标志与取消任务是同一步：只取消任务不置位的话，重连循环会
    /// 在下一次握手前检查不到标志，把连接重新建起来。
    pub(in crate::workspace) fn stop_vault_notify(&mut self) {
        self.vault_notify.stop();
        // 状态一并清掉：通道不存在与通道失败是两件事，留着上一次的失败原因会
        // 让界面显示一条已经不成立的结论。
        self.vault_notify.status = None;
    }

    /// 订阅状态变化后的联动。
    ///
    /// 订阅状态全仓只在一处写入（`payment.rs` 的订阅状态刷新），因此这里
    /// 同时处理「订阅变活」与「订阅失效」两件事，且都以刷新后的状态为准。
    ///
    /// 变活时：清掉门禁的「下次不再弹」标记、弹权益提示弹窗、重新拉起
    /// 通知通道。失效时：停掉通知通道与周期探测。
    ///
    /// 通知通道与同步的处置不同：同步是「失败后重试」，留着就行，续订后
    /// 自然恢复；通知是「必须一直在线才收得到变更」，停了就必须重新拉起，
    /// 否则跨设备变更再也收不到。失效期间留着它会维持一条无用连接并
    /// 持续重连，重连失败时还会产生「服务端不可达」这类误导性状态。
    pub(in crate::workspace) fn react_to_subscription_change(
        &mut self,
        had_status: bool,
        was_active: bool,
        is_active: bool,
        cx: &mut gpui::Context<Self>,
    ) {
        match subscription_reaction(had_status, was_active, is_active) {
            SubscriptionReaction::None => return,
            SubscriptionReaction::BecameActive => {
                self.clear_vault_setup_prompt_dismissal();
                self.prompt_subscription_activated(cx);
            }
            // 首次取数就已是有效订阅：只是恢复会话，不是刚订阅。
            //
            // 不弹权益提示——对一个几天前就订过的用户说「你刚开通了 Pro」
            // 是谎报。也不清门禁的「下次不再弹」标记：那是用户明确做过的
            // 选择，重新登录不该把那个选择翻掉。
            //
            // 通知通道仍然要接上。
            SubscriptionReaction::FirstReadActive => {}
            SubscriptionReaction::BecameInactive => {
                self.stop_vault_notify();
                return;
            }
        }
        // 订阅补齐后把用户此前勾上的同步意图兑现成真的在同步。
        // 续订后把通知通道重新拉起来：之前失效期间停掉了，不重拉
        // 跨设备变更就再也收不到。
        self.resume_vault_cloud_sync_if_intended(cx);
    }

    /// 清掉当前账号门禁的「下次不再弹」标记。
    ///
    /// 门禁遮罩的语义是「用户没看见这个提示」，不是「用户不许拒绝」。
    /// 订阅后关于已购权益的告知是另一件事，不该被同一个标记吞掉。
    fn clear_vault_setup_prompt_dismissal(&mut self) {
        let Some(user_id) = self.vault_user_id() else {
            return;
        };
        let cleared = self
            .settings_store
            .settings_mut()
            .vault
            .clear_setup_prompt_dismissal(user_id);
        if !cleared {
            return;
        }
        if let Err(error) = self.settings_store.save() {
            eprintln!("failed to persist the vault setup prompt dismissal reset: {error}");
        }
    }

    /// 处理一条通知事件。
    ///
    /// 返回 `true` 表示登录已不可恢复，接收循环应当退出。
    fn handle_vault_notify_event(
        &mut self,
        event: taim_member::backend::notification::NotificationEvent,
        cx: &mut gpui::Context<Self>,
    ) -> bool {
        let baseline = self.vault_version_baseline();
        match super::vault_notify::action_for_event(event, baseline) {
            NotificationAction::TriggerSync => {
                self.schedule_vault_sync_debounced(cx);
                false
            }
            NotificationAction::Ignore => false,
            NotificationAction::Probe => {
                // 重连后立即探测一次：连接断开期间服务端发生的变更，客户端
                // 一律没收到通知。
                self.probe_vault_version(cx);
                false
            }
            NotificationAction::SessionExpired => {
                self.stop_vault_notify();
                self.vault_notify.stop_local_change_wake();
                self.handle_session_expired(
                    crate::workspace::sign_in_prompt::SignInPromptReason::Generic,
                    None,
                    cx,
                );
                true
            }
            NotificationAction::UpdateStatus(status) => {
                // 状态变化要落到界面上：用户要能看到通道是否可用，以及不可用时
                // 的原因，而不是只能从日志里找。
                self.vault_notify.status = Some(status);
                cx.notify();
                false
            }
        }
    }

    /// 去抖后触发一次同步。
    ///
    /// 通知帧可能连着来：逐条触发会让同一批变更反复拉取。去抖窗口从第一次
    /// 触发起算，不因后续触发重置——这样窗口长度是触发频率的上界。
    fn schedule_vault_sync_debounced(&mut self, cx: &mut gpui::Context<Self>) {
        // 保留新句柄会取消上一次未到期的去抖：连续通知只触发一次同步。
        let timer = cx.background_executor().timer(super::vault_notify::VAULT_NOTIFY_DEBOUNCE);
        self.vault_notify.debounce_task = Some(cx.spawn(async move |weak, cx| {
            timer.await;
            let _ = weak.update(cx, |workspace, cx| {
                workspace.vault_notify.debounce_task = None;
                workspace.start_vault_sync_now(cx);
            });
        }));
    }

    /// 周期探测：读回云端版本号，与基线比对。
    ///
    /// 探测是通知的兜底，不依赖长连接：连接断开、客户端进程被杀时通知一律
    /// 丢失，探测是独立于连接状态的补漏路径。
    pub(in crate::workspace) fn probe_vault_version(&mut self, cx: &mut gpui::Context<Self>) {
        if !self.vault_cloud_sync_enabled() {
            return;
        }
        if self.connection_store.vault_backend().is_none() {
            return;
        }
        let Some(client) = vault_client() else {
            return;
        };
        let baseline = self.vault_version_baseline();
        let task = cx.spawn(async move |weak, cx| {
            let handle = e2ee_vault::runtime::spawn_vault_status(client);
            let result = e2ee_vault::runtime::flatten_join(handle.await);
            let _ = weak.update(cx, |workspace, cx| {
                workspace.vault_notify.probe_request_task = None;
                if let Ok(response) = result {
                    let remote = response.vault_version as u64;
                    if super::vault_notify::VersionComparison::compare(remote, baseline)
                        == super::vault_notify::VersionComparison::Different
                    {
                        workspace.schedule_vault_sync_debounced(cx);
                    }
                }
                cx.notify();
            });
        });
        self.vault_notify.probe_request_task = Some(task);
    }

    /// 起周期探测的定时任务。
    fn start_vault_probe(&mut self, cx: &mut gpui::Context<Self>) {
        if self.vault_notify.probe_task.is_some() {
            return;
        }
        let timer = cx
            .background_executor()
            .timer(super::vault_notify::VAULT_PROBE_INTERVAL);
        let task = cx.spawn(async move |weak, cx| {
            timer.await;
            let _ = weak.update(cx, |workspace, cx| {
                workspace.vault_notify.probe_task = None;
                workspace.probe_vault_version(cx);
                // 探测完再排下一次：一次探测失败不该把整条兜底路径掐掉。
                if workspace.vault_cloud_sync_enabled() {
                    workspace.start_vault_probe(cx);
                }
            });
        });
        self.vault_notify.probe_task = Some(task);
    }

    /// 该账号的版本基线。
    fn vault_version_baseline(&self) -> Option<u64> {
        let user_id = self.vault_user_id()?;
        self.settings_store
            .settings()
            .vault
            .vault_version_baseline(user_id)
    }

    /// 记下该账号的版本基线。
    ///
    /// 只在一次同步成功后调用：同步失败时云端状态未知，不猜。
    fn remember_vault_version_baseline(&mut self, version: u64) {
        let Some(user_id) = self.vault_user_id() else {
            return;
        };
        self.settings_store
            .settings_mut()
            .vault
            .set_vault_version_baseline(user_id, version);
        if let Err(error) = self.settings_store.save() {
            // 写不下去时本次仍按新值生效，但下次启动会回到旧值——如实告知，
            // 不能让用户以为基线已经记住了。
            eprintln!("failed to persist the vault version baseline: {error}");
        }
    }

    /// 重连退避的基线延迟。
    ///
    /// 复用终端重连设置（`ReconnectSettings`），不为通知连接另设一套参数。
    fn reconnect_base_delay(&self) -> std::time::Duration {
        let reconnect = &self.settings_store.settings().reconnect;
        std::time::Duration::from_millis(reconnect.base_delay_ms.max(1) as u64)
    }

    /// 重连退避的上限延迟。
    fn reconnect_max_delay(&self) -> std::time::Duration {
        let reconnect = &self.settings_store.settings().reconnect;
        std::time::Duration::from_millis(reconnect.max_delay_ms.max(1) as u64)
    }

    /// 重连的最大尝试次数。
    fn reconnect_max_attempts(&self) -> u32 {
        let reconnect = &self.settings_store.settings().reconnect;
        reconnect.max_attempts.max(1) as u32
    }

    /// 推一条加密口令相关的通知。
    ///
    /// 账号页的既有约定是失败走通知中心，不在卡内弹模态——这里沿用同一套。
    pub(in crate::workspace) fn push_vault_notification(
        &mut self,
        body_key: &str,
        severity: oxideterm_notification_center::NotificationSeverity,
    ) {
        let title = self.i18n.t("settings_view.account.vault_section_title").to_string();
        let body = self.i18n.t(body_key).to_string();
        self.notification_center.notifications.push(
            oxideterm_notification_center::NotificationKind::Transfer,
            severity,
            title,
            Some(body),
            oxideterm_notification_center::NotificationScope::Global,
            Some(format!("taim-vault:{body_key}")),
        );
    }

    /// 设置加密口令。
    ///
    /// 成功后立刻写钥匙串：下次启动不必再输口令。
    pub(in crate::workspace) fn submit_vault_setup(&mut self, cx: &mut gpui::Context<Self>) {
        if self.vault_gate.pending {
            return;
        }
        // 校验前必须把聚焦中的草稿交回门禁状态：口令的副本只在焦点所在的
        // 那一处存在，不交回就等于拿空串去比对另一个框的内容。
        self.commit_focused_vault_input();
        if self.vault_gate.validate_new_password().is_err() {
            cx.notify();
            return;
        }
        let Some(user_id) = self.vault_user_id() else {
            self.vault_gate.note_operation_failure();
            cx.notify();
            return;
        };
        let password = self.vault_gate.take_new_password();
        self.vault_gate.pending = true;
        self.vault_gate.error = None;
        let task = cx.spawn(async move |weak, cx| {
            let result = match vault_client() {
                Some(client) => {
                    let handle = e2ee_vault::runtime::spawn_initialize_vault(client, password);
                    e2ee_vault::runtime::flatten_join(handle.await)
                }
                None => Err(VaultError::Transport(anyhow::anyhow!(
                    "无法构造 vault 客户端"
                ))),
            };
            let _ = weak.update(cx, |workspace, cx| {
                workspace.vault_gate.pending = false;
                match result {
                    Ok(unlocked) => {
                        // 设完口令后立即写钥匙串：下次启动不必再输口令。
                        let keychain = VaultKeychain::new();
                        if let Err(error) = store_unlocked_vault(&keychain, user_id, &unlocked) {
                            // 缓存写不进去不影响本次解锁：本次会话仍持有密钥。
                            // 但下次启动要重输口令，所以要如实告知。
                            workspace.vault_gate.note_operation_failure();
                            cx.notify();
                            let _ = error;
                            return;
                        }
                        // 设完口令后直接进入：口令刚由用户输入，数据密钥已在手。
                        workspace.vault_gate.stage = VaultGateStage::Unlocked;
                        workspace.vault_gate.status = Some(VaultStatus::Initialized);
                        // 对话框与门禁遮罩共用同一批口令输入框，成功后必须
                        // 关掉它，否则用户还停在一个已经完成的表单上。
                        workspace.close_vault_dialog(cx);
                        workspace.activate_vault(&unlocked.encryption_key, cx);
                    }
                    Err(error) => {
                        workspace.vault_gate.stage = stage_for_error(&error);
                        workspace.vault_gate.note_operation_failure();
                    }
                }
                cx.notify();
            });
        });
        self.vault_gate_task = Some(task);
    }

    /// 用现有加密口令解锁。
    ///
    /// 口令错与服务端异常都给同一句提示：区分开等于给攻击者一个判断
    /// 口令是否正确的侧信道。
    pub(in crate::workspace) fn submit_vault_unlock(&mut self, cx: &mut gpui::Context<Self>) {
        if self.vault_gate.pending {
            return;
        }
        // 同设口令路径：解锁口令的副本也在焦点所在处，校验前先交回。
        self.commit_focused_vault_input();
        let Some(user_id) = self.vault_user_id() else {
            self.vault_gate.note_operation_failure();
            cx.notify();
            return;
        };
        let password = self.vault_gate.take_unlock_password();
        self.vault_gate.pending = true;
        self.vault_gate.error = None;
        let task = cx.spawn(async move |weak, cx| {
            let result = match vault_client() {
                Some(client) => {
                    let handle = e2ee_vault::runtime::spawn_unlock_vault(client, password);
                    e2ee_vault::runtime::flatten_join(handle.await)
                }
                None => Err(VaultError::Transport(anyhow::anyhow!(
                    "无法构造 vault 客户端"
                ))),
            };
            let _ = weak.update(cx, |workspace, cx| {
                workspace.vault_gate.pending = false;
                match result {
                    Ok(unlocked) => {
                        // 解锁成功后立即写钥匙串，使下次启动免输口令。
                        let keychain = VaultKeychain::new();
                        if let Err(error) = store_unlocked_vault(&keychain, user_id, &unlocked) {
                            // 缓存写不进去不影响本次解锁：本次会话仍持有密钥。
                            // 但下次启动要重输口令，所以要如实告知。
                            workspace.vault_gate.note_operation_failure();
                            cx.notify();
                            let _ = error;
                            return;
                        }
                        workspace.vault_gate.stage = VaultGateStage::Unlocked;
                        // 同设口令路径：成功后对话框要关掉。
                        workspace.close_vault_dialog(cx);
                        workspace.activate_vault(&unlocked.encryption_key, cx);
                    }
                    Err(error) => {
                        workspace.vault_gate.stage = match error {
                            VaultError::NotInitialized => VaultGateStage::RequireSetup,
                            _ => VaultGateStage::RequireUnlock,
                        };
                        workspace.vault_gate.note_unlock_failure();
                    }
                }
                cx.notify();
            });
        });
        self.vault_gate_task = Some(task);
    }

    /// 修改加密口令。
    ///
    /// 旧口令解开私钥，新口令重新封装；私钥不变故数据密钥不变，记录不需要
    /// 重加密。改密**不吊销**登录态，本机继续可用。
    ///
    /// `if_match` 用服务端当前的 `vault_version`：服务端用它做 CAS，版本落后
    /// 时按冲突拒绝——别的设备先改了密，这台机器就不能拿旧版本盖上去。
    pub(in crate::workspace) fn submit_vault_change_password(
        &mut self,
        cx: &mut gpui::Context<Self>,
    ) {
        if self.vault_gate.pending {
            return;
        }
        // 校验前必须把聚焦中的草稿交回门禁状态：口令的副本只在焦点所在的
        // 那一处存在，不交回就等于拿空串去比对另一个框的内容。
        self.commit_focused_vault_input();
        if self.vault_gate.validate_current_password().is_err() {
            cx.notify();
            return;
        }
        if self.vault_gate.validate_new_password().is_err() {
            cx.notify();
            return;
        }
        let Some(version) = self.vault_status_ready().then_some(self.vault_gate.vault_version)
        else {
            // 没有服务端版本号就构造不出合法的 CAS 请求：不能凭猜测写版本。
            self.vault_gate.note_operation_failure();
            cx.notify();
            return;
        };
        let current_password = self.vault_gate.take_current_password();
        let new_password = self.vault_gate.take_new_password();
        let Some(user_id) = self.vault_user_id() else {
            self.vault_gate.note_operation_failure();
            cx.notify();
            return;
        };
        self.vault_gate.pending = true;
        self.vault_gate.error = None;
        let task = cx.spawn(async move |weak, cx| {
            let result = match vault_client() {
                Some(client) => {
                    let handle = e2ee_vault::runtime::spawn_change_password(
                        client,
                        current_password,
                        new_password,
                        version,
                    );
                    e2ee_vault::runtime::flatten_join(handle.await)
                }
                None => Err(VaultError::Transport(anyhow::anyhow!(
                    "无法构造 vault 客户端"
                ))),
            };
            // 改密成功后要重新取一次凭据：服务端换掉了盐与私钥密文，本机
            // 缓存里那份用新口令解不开。取回新的立刻写回钥匙串，本机不留
            // 过期材料。
            let refreshed = match result {
                Ok(updated) => match vault_client() {
                    Some(client) => {
                        let handle = e2ee_vault::runtime::spawn_get_credentials(client);
                        let credentials =
                            e2ee_vault::runtime::flatten_join(handle.await).ok();
                        Some((updated, credentials))
                    }
                    None => Some((updated, None)),
                },
                Err(error) => {
                    let _ = error;
                    None
                }
            };
            let _ = weak.update(cx, |workspace, cx| {
                workspace.vault_gate.pending = false;
                let Some((updated, credentials)) = refreshed else {
                    workspace.vault_gate.note_operation_failure();
                    cx.notify();
                    return;
                };
                // 版本号必须跟上去：下一次写入要用新的版本号做 CAS，
                // 拿旧版本号写会被判为冲突。
                workspace.vault_gate.status = Some(VaultStatus::Initialized);
                workspace.vault_gate.vault_version = updated.vault_version;
                // 私钥密文与 nonce 已过期，先清掉再写新的：先写后清会把
                // 新值一起清掉。
                //
                // 拉取失败也要清：过期的私钥密文留着就是错的材料，而它
                // 什么时候需要由用它的路径自己再取一次。
                let keychain = VaultKeychain::new();
                if let Err(error) = keychain.clear_encrypted_private_key(user_id) {
                    eprintln!("failed to clear the stale vault private key: {error}");
                }
                if let Some(credentials) = credentials {
                    if let Err(error) = keychain.store_encrypted_private_key(
                        user_id,
                        &credentials.encrypted_private_key,
                        &credentials.nonce,
                    ) {
                        // 写不进去不影响本次会话：数据密钥还在，本机仍可用。
                        // 这一项只是缓存，下次需要时重新取即可。
                        eprintln!("failed to cache the refreshed vault private key: {error}");
                    }
                }
                workspace.close_vault_dialog(cx);
                workspace.push_vault_notification(
                    "settings_view.account.vault_password_changed",
                    oxideterm_notification_center::NotificationSeverity::Info,
                );
                cx.notify();
            });
        });
        self.vault_gate_task = Some(task);
    }

    /// 发起重置保险箱：进入不可逆告知阶段。
    ///
    /// 两个入口（设置页的「重置保险箱」与解锁提示页的「忘记加密口令」）
    /// 都调它：它们指向同一个流程，只是可及时机不同。
    pub(in crate::workspace) fn begin_vault_reset(&mut self, cx: &mut gpui::Context<Self>) {
        if self.vault_gate.pending {
            return;
        }
        self.vault_gate.begin_vault_reset();
        cx.notify();
    }

    /// 推进到下一道确认。
    ///
    /// 从不可逆告知推进时进入身份层复核：用户要重新走一次 Apple 登录
    /// （Face ID）。这一步证明发起者是账号持有人，而不是持有泄露令牌的人。
    ///
    /// 复核这一步**不能靠点按钮跳过**：在复核阶段再点「继续」是重试复核，
    /// 不是承认复核已通过。只有复核成功的回调才会推进到打短语那一步。
    pub(in crate::workspace) fn advance_vault_reset(&mut self, cx: &mut gpui::Context<Self>) {
        match self.vault_gate.reset_stage {
            VaultResetStage::Warning => {
                self.vault_gate.advance_vault_reset();
                self.reauthenticate_for_vault_reset(cx);
            }
            VaultResetStage::Reauth => {
                // 复核未完成：再点「继续」是重新发起复核，不是跳过它。
                self.reauthenticate_for_vault_reset(cx);
            }
            VaultResetStage::Confirmation | VaultResetStage::Idle => {}
        }
        cx.notify();
    }

    /// 放弃重置流程。
    pub(in crate::workspace) fn cancel_vault_reset(&mut self, cx: &mut gpui::Context<Self>) {
        self.vault_gate.cancel_vault_reset();
        cx.notify();
    }

    /// 处理重置弹层上的按键。
    ///
    /// 回车提交当前阶段的动作；其余按键走既有的输入处理，让 IME 合成、
    /// 选区与删除都能用——确认短语那一屏要能逐字核对。
    ///
    /// 方向键与编辑快捷键必须走共享的文本输入处理：`handle_settings_input_key`
    /// 只认 escape/enter/退格，方向键落到它那里就被吞掉，光标因此不动。
    /// 顺序与门禁、应用锁一致，见 `handle_vault_gate_key` 与 `app_lock.rs`。
    pub(in crate::workspace) fn handle_vault_reset_dialog_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        if self.vault_gate.reset_stage == VaultResetStage::Idle {
            return;
        }
        if self.defer_active_ime_key(&event.keystroke, window, cx) {
            return;
        }
        let key = event.keystroke.key.as_str();
        match key {
            "escape" => self.cancel_vault_reset(cx),
            "enter" | "return" => match self.vault_gate.reset_stage {
                VaultResetStage::Warning | VaultResetStage::Reauth => {
                    self.advance_vault_reset(cx)
                }
                VaultResetStage::Confirmation => self.submit_vault_reset(cx),
                VaultResetStage::Idle => {}
            },
            _ => {
                if self.handle_active_text_input_edit_shortcut(&event.keystroke, cx)
                    || self.handle_active_text_input_delete_selection(&event.keystroke, cx)
                    || self.handle_active_text_input_navigation(&event.keystroke, cx)
                {
                } else {
                    let _ = self.handle_settings_input_key(event, cx);
                }
            }
        }
    }

    /// 身份层复核：重新走一次 Apple 登录。
    ///
    /// 复用既有的登录流程而不是另发明一套：登录桥接票据、Apple 凭据请求、
    /// 会话落盘都在 `AccountState::run_sign_in` 里，重写一套等于绕过
    /// 既有的一条路径。复用之后，登录成功签发的访问令牌就是服务端判定
    /// 「刚刚重新认证过」的凭据。
    ///
    /// 登录失败时流程停在这一步：用户还没过身份层复核，不能继续打短语。
    fn reauthenticate_for_vault_reset(&mut self, cx: &mut gpui::Context<Self>) {
        if self.signin_task.is_some() {
            // 已有登录在途：不能叠发第二个 Apple 登录面板。
            return;
        }
        let Some(state) = self.account.take() else {
            // 账号状态缺失时拿不到登录配置，此时没法做身份层复核。
            self.vault_gate.error = Some(
                "settings_view.account.vault_reset_reauth_failed".to_string(),
            );
            return;
        };
        self.vault_gate.pending = true;
        let task = cx.spawn(async move |weak, cx| {
            let (state, outcome) = state.run_sign_in().await;
            let _ = weak.update(cx, |workspace, cx| {
                workspace.account = Some(state);
                workspace.vault_gate.pending = false;
                match outcome {
                    crate::workspace::member::SignInOutcome::Success(_) => {
                        // 复核通过：推进到打短语那一步。这里走状态机层的
                        // 推进而不是工作区层的：工作区层在复核阶段会再发起
                        // 一次复核，那样就成了自己等自己的死循环。
                        workspace.vault_gate.advance_vault_reset();
                    }
                    _ => {
                        // 复核没通过：流程停在这里，不推进。
                        workspace.vault_gate.error = Some(
                            "settings_view.account.vault_reset_reauth_failed".to_string(),
                        );
                    }
                }
                // 在途标记必须清：不清的话用户走完这一次复核后就再也发不起
                // 登录，也发不起下一次复核——槽位一直被占着。
                workspace.signin_task = None;
                cx.notify();
            });
        });
        self.signin_task = Some(task);
    }

    /// 执行重置：删云端、删本机、把状态置回未启用。
    ///
    /// 三道确认在到达这里之前已经全部走完：不可逆告知、身份层复核、
    /// 手打确认短语。短语在本地先校验一次，服务端再校验一次。
    ///
    /// 清理顺序有讲究：**云端先删，本机后清**。反过来会出现「本机已清空、
    /// 云端还在」的中途态——那时用户以为数据没了，实际上云端还有一份，
    /// 而云端那一份已经再也解不开了。
    pub(in crate::workspace) fn submit_vault_reset(&mut self, cx: &mut gpui::Context<Self>) {
        if self.vault_gate.pending {
            return;
        }
        // 校验前必须把聚焦中的草稿交回门禁状态：短语的副本只在焦点所在的
        // 那一处存在，不交回就等于拿空串去比对。
        self.commit_focused_vault_input();
        if self.vault_gate.validate_reset_confirmation().is_err() {
            cx.notify();
            return;
        }
        let Some(version) = self.vault_status_ready().then_some(self.vault_gate.vault_version)
        else {
            // 没有服务端版本号就构造不出合法的 CAS 请求：不能凭猜测写版本。
            self.vault_gate.note_operation_failure();
            cx.notify();
            return;
        };
        let Some(user_id) = self.vault_user_id() else {
            self.vault_gate.note_operation_failure();
            cx.notify();
            return;
        };
        self.vault_gate.pending = true;
        self.vault_gate.error = None;
        let task = cx.spawn(async move |weak, cx| {
            let result = match vault_client() {
                Some(client) => {
                    let handle = e2ee_vault::runtime::spawn_delete_credentials(
                        client,
                        version,
                        super::vault_gate::VAULT_RESET_CONFIRMATION,
                    );
                    e2ee_vault::runtime::flatten_join(handle.await)
                }
                None => Err(VaultError::Transport(anyhow::anyhow!(
                    "无法构造 vault 客户端"
                ))),
            };
            let _ = weak.update(cx, |workspace, cx| {
                workspace.vault_gate.pending = false;
                match result {
                    Ok(_) => {
                        workspace.purge_local_vault_after_reset(user_id, cx);
                    }
                    Err(error) => {
                        workspace.vault_gate.error = Some(vault_reset_error_key(&error));
                    }
                }
                cx.notify();
            });
        });
        self.vault_gate_task = Some(task);
    }

    /// 清空本机的保险箱数据，并把 E2EE 状态置回未启用。
    ///
    /// 清理范围：本机 vault 记录文件与墓碑、钥匙串的数据密钥项与根密钥
    /// 密文项。**令牌项保留**——身份层没有结束，重置的是加密层。
    ///
    /// 内存里的数据密钥由 vault 后端持有：把后端摘掉即可，随之丢掉
    /// 那份密钥。`purge_all` 不记脏：本机已无任何可上传的内容，记脏会让
    /// 同步空跑一轮，还可能把空的删除集发到云端。
    fn purge_local_vault_after_reset(
        &mut self,
        user_id: VaultUserId,
        cx: &mut gpui::Context<Self>,
    ) {
        // 先清本机记录再摘后端：后端持有数据密钥的副本，摘掉它内存里的
        // 那份密钥就没有别的持有者了；而清记录要经由后端，摘了就够不着。
        if let Some(backend) = self.connection_store.vault_backend() {
            if let Err(error) = backend.purge_all() {
                // 记录删不掉时不能谎报成功：本机还有解不开的密文。
                eprintln!("failed to purge the local vault records: {error:#}");
                self.vault_gate.note_operation_failure();
                return;
            }
        }
        // 后端摘掉后本机不再持有数据密钥：内存里的那份随之消失。
        if let Err(error) = self.connection_store.set_vault_backend(None) {
            // 摘不掉后端时本机数据还在加密态，状态不能谎报成「未启用」。
            eprintln!("failed to detach the vault backend after the reset: {error:#}");
            self.vault_gate.note_operation_failure();
            return;
        }
        // 内存里的主机列表也要清：记录文件删了，内存那份还在，界面上仍会
        // 显示旧的主机，而下次保存会把它们按非加密格式写回磁盘——那正是
        // 「已删除」与「明文重新落盘」互相矛盾。重新装载时已没有 vault
        // 后端，装出来的是整文件里的内容，四类业务数据在迁移时已从整文件
        // 剥掉，结果为空集。与登出清理同一条路径。
        //
        // 重载失败要当失败处理：内存里那份还在，而 vault 后端已经摘掉，
        // 此时状态若报成「未启用」，用户以为数据没了，下一次保存却会把
        // 它们明文写回磁盘。
        match self.connection_store.reload_preserving_vault() {
            Ok(store) => self.connection_store = store,
            Err(error) => {
                eprintln!("failed to reload the connections after the vault reset: {error:#}");
                self.vault_gate.note_operation_failure();
                return;
            }
        }
        // 钥匙串三项全删：数据密钥、根密钥密文、密文 nonce。
        let keychain = VaultKeychain::new();
        if let Err(error) = keychain.clear(user_id) {
            eprintln!("failed to clear the vault keychain after the reset: {error:#}");
        }
        // 状态置回未启用：服务端已没有凭据行，本机也没有可用的密钥。
        self.vault_gate.status = Some(VaultStatus::NotInitialized);
        self.vault_gate.vault_version = 0;
        self.vault_gate.stage = VaultGateStage::RequireSetup;
        self.vault_gate.cancel_vault_reset();
        self.vault_gate.dialog = None;
        self.push_vault_notification(
            "settings_view.account.vault_reset_done",
            oxideterm_notification_center::NotificationSeverity::Info,
        );
        cx.notify();
    }

    /// 清理当前账号在钥匙串里的加密列缓存。
    ///
    /// 显式登出要删三项：数据密钥、根密钥密文、密文 nonce。`clear` 按
    /// 用户编号精确删除，不影响同机其它账号。
    pub(in crate::workspace) fn clear_vault_keychain(&mut self) {
        let Some(user_id) = self.vault_user_id() else {
            // 拿不到用户编号时**不能**盲删：可能删掉另一个账号的密钥。
            // 宁可留下缓存，也不动别人的。
            return;
        };
        let keychain = VaultKeychain::new();
        let _ = keychain.clear(user_id);
        self.vault_gate.user_id = None;
        self.vault_gate.status = None;
        self.vault_gate.stage = VaultGateStage::Undetermined;
    }

    /// 装上「本地保存完成」的回调。
    ///
    /// 回调把「本地有未上云的变更」转成一次云端同步。这是本地变更唯一的
    /// 上传路径：云端探测与云端通知的判据都是云端版本号，而本地写入不
    /// 改变云端版本号——没有这条回调，本地新增的主机永远传不上云。
    ///
    /// 回调只能标一个「有变更」的信号：存储层拿不到 `&mut App`，更新
    /// 工作区必须回到 GPUI 线程。因此回调标记唤醒，由一个常驻任务把信号
    /// 转成工作区上的更新。
    ///
    /// 重新解锁会走到这里，因此先停掉上一个唤醒器：旧任务不醒就会一直
    /// 挂着，旧回调也已经被新回调替换。
    fn install_vault_save_observer(&mut self, cx: &mut gpui::Context<Self>) {
        if let Some(previous) = self.vault_notify.local_change_wake.take() {
            previous.stop();
        }
        let wake = ActiveDeliveryWake::default();
        let observer_wake = wake.clone();
        self.connection_store.set_save_observer(Some(Arc::new(move || {
            observer_wake.mark();
        })));
        self.vault_notify.local_change_wake = Some(wake.clone());
        let weak_workspace = cx.weak_entity();
        // 工作区释放时停掉监听任务：它靠唤醒器醒来，不停就会一直挂着空转。
        // 唤醒器的生命周期跟着工作区走，不跟着云同步开关走——开关关掉只该
        // 停掉与云端的交互，本地变更的信号还得留着，开关再打开时立即恢复。
        let release_wake = wake.clone();
        cx.on_release(move |_, _| {
            release_wake.stop();
        })
        .detach();
        cx.spawn(async move |_entity, cx| {
            loop {
                wake.wait().await;
                if wake.is_stopped() {
                    break;
                }
                if !wake.take() {
                    continue;
                }
                let _ = weak_workspace.update(cx, |workspace, cx| {
                    workspace.schedule_vault_sync_on_local_change(cx);
                });
            }
        })
        .detach();
    }

    /// 解锁成功后把 vault 后端挂到连接存储上，并迁移旧数据。
    ///
    /// 这一步是「登录用户统一加密」的落点：不挂后端，数据仍走整文件加密
    /// 与 OS 钥匙串，两套机制并存就等于没有一个权威来源。
    ///
    /// 迁移在挂后端**之后**做：迁移要写入 vault 记录，后端得先在位。
    /// 迁移失败不阻断进入应用——本地旧数据还在，只是还没迁完。
    pub(in crate::workspace) fn activate_vault(
        &mut self,
        encryption_key: &zeroize::Zeroizing<[u8; 32]>,
        cx: &mut gpui::Context<Self>,
    ) {
        let Some(data_dir) = default_connections_path().parent().map(PathBuf::from) else {
            self.vault_gate.note_operation_failure();
            cx.notify();
            return;
        };
        let backend = match VaultBackend::new(&data_dir, encryption_key.clone()) {
            Ok(backend) => std::sync::Arc::new(backend),
            Err(error) => {
                // 后端建不起来（目录不可写等）：本地数据仍在整文件里，
                // 不能让用户进不了应用。
                tracing::warn!("failed to open the vault backend: {error:#}");
                self.vault_gate.note_operation_failure();
                cx.notify();
                return;
            }
        };
        if let Err(error) = self.connection_store.set_vault_backend(Some(backend.clone())) {
            tracing::warn!("failed to attach the vault backend: {error:#}");
            self.vault_gate.note_operation_failure();
            cx.notify();
            return;
        }
        self.install_vault_save_observer(cx);
        // 迁移：把还在整文件里的散落数据转成 vault 记录。
        //
        // 迁移只做一次：迁过的数据整文件里已经没有了，下次登录时
        // `has_vault_managed_data` 判为假，直接跳过。
        if let Err(error) = oxideterm_connections::migrate_to_vault(
            &mut self.connection_store,
            &backend,
        ) {
            // 迁移失败保留原数据：整文件还在，数据没丢。用户下次登录
            // 会重试，幂等按 `record_id` 判定。
            eprintln!("failed to migrate the local data into the vault: {error}");
        }
        // 后端挂载完成后再兑现同步选择，避免口令就绪但订阅未生效时上云。
        self.resume_vault_cloud_sync_if_intended(cx);
    }

    /// 起后台任务做一次云端同步。
    ///
    /// 同步在后台跑，界面不阻塞，本地读路径全程可用。拉取失败不阻断进入
    /// 应用——本地数据仍然可用，只是跨设备数据没到位。失败要可见：
    /// 走通知中心。
    ///
    /// 拉取在上传之前：先把云端已有的记录拉下来，本地再决定要不要覆盖云端。
    /// 顺序反了会把本地还没上传的旧版本先推上去。
    fn start_vault_sync(
        &mut self,
        backend: std::sync::Arc<VaultBackend>,
        cx: &mut gpui::Context<Self>,
    ) {
        let Some(client) = vault_client() else {
            return;
        };
        // 记下发起时的变更代号：同步成功后只清掉这一批，发起之后写入的
        // 记录这轮没上传过，要留给下一轮。
        let dirty_generation = backend.dirty_generation();
        let runner = VaultSyncRunner::new(backend, client);
        let task = cx.spawn(async move |weak, cx| {
            // 同步要发 HTTP，必须在 Tokio 上驱动：`reqwest` 用
            // `tokio::time::sleep` 算超时，在 GPUI 的 executor 上 await 会因
            // 没有 Tokio 上下文而 panic。
            let outcome = match vault_sync::spawn_vault_sync(runner).await {
                Ok(outcome) => outcome,
                // 任务本身没跑完（取消或 panic）：同步状态不完整，如实报失败，
                // 不能当成「什么都没发生」而静默。
                Err(error) => VaultSyncOutcome::task_failed(error),
            };
            let _ = weak.update(cx, |workspace, cx| {
                // 拉取写入的是记录文件，内存里的存储看不到它们。拉取有新增时
                // 必须重新装载，否则界面上的主机列表还是拉取前的那份——跨设备
                // 数据到了磁盘却进不了界面。
                if let Err(error) = &outcome.pull {
                    workspace.report_vault_sync_failure(error);
                }
                if let Err(error) = &outcome.upload {
                    workspace.report_vault_sync_failure(error);
                }
                if matches!(outcome.pull, Ok(count) if count > 0) {
                    match workspace.connection_store.reload_preserving_vault() {
                        Ok(store) => workspace.connection_store = store,
                        Err(error) => {
                            eprintln!("failed to reload the connections after the vault pull: {error:#}");
                        }
                    }
                }
                // 同步成功才更新基线：失败时云端状态未知，记一个猜出来的版本
                // 会让下一次探测漏掉真实变更。
                if let Some(version) = outcome.vault_version {
                    workspace.remember_vault_version_baseline(version as u64);
                }
                // 上传成功才清变更：失败时云端状态未知，清掉会让这批
                // 变更永远不再被触发。
                //
                // 只清到发起时的代号：同步期间新写入的记录这轮没上传过，
                // 清掉它们就永远传不上云了。
                if outcome.upload.is_ok() {
                    if let Some(backend) = workspace.connection_store.vault_backend() {
                        backend.clear_dirty_through(dirty_generation);
                    }
                }
                // 同步期间来过新触发：当前这轮结束后补跑一次。
                // 不并发跑两个同步——两次同步会拿同一份 `vault_version` 写，
                // 后写的必然版本冲突。
                //
                // 先腾出在途槽位，再补跑：`start_vault_sync_now` 以「有在途
                // 任务」为拒绝并发的判据，槽位不腾出来就只会记下 pending
                // 而不真的发起下一轮。
                workspace.vault_sync_task = None;
                if std::mem::take(&mut workspace.vault_sync_pending) {
                    workspace.start_vault_sync_now(cx);
                }
                cx.notify();
            });
        });
        self.vault_sync_task = Some(task);
    }

    /// 上报一次云端同步失败。
    ///
    /// 无订阅资格与其它故障分开处置：前者是权益状态变化，不是故障；
    /// 其余故障只是同步没成功，重试或稍后再试即可。
    ///
    /// 处置方式由 `VaultSyncFailure::disposition` 决定：无资格时只记日志、
    /// 不推通知（失效原因用户自己知道，反复通知只会变成噪音，而开关已经
    /// 显示为关闭且置灰）；其它故障仍然走通知中心——失败发生在后台，
    /// 用户看不到任何反馈，只能靠「数据没上云」反推。
    fn report_vault_sync_failure(&mut self, error: &anyhow::Error) {
        let failure = VaultSyncFailure::classify(error);
        match failure.disposition() {
            VaultSyncFailureDisposition::Silent => {
                eprintln!("the vault sync was rejected: no active subscription");
            }
            VaultSyncFailureDisposition::Notify => {
                eprintln!("failed to sync the vault records: {error:#}");
                self.push_vault_notification(
                    "settings_view.account.vault_sync_failed",
                    oxideterm_notification_center::NotificationSeverity::Warning,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_read_of_an_active_subscription_is_not_treated_as_a_new_purchase() {
        // 重新登录后订阅本来就有效：首次取数拿到 active 不等于用户刚
        // 订阅。对一个几天前就订过的用户弹「你刚开通了 Pro」是谎报，
        // 且会与登录时的口令门禁撞在一起，两个弹窗一起出现。
        assert_eq!(
            subscription_reaction(false, false, true),
            SubscriptionReaction::FirstReadActive
        );
    }

    #[test]
    fn a_genuine_subscription_change_still_announces_the_purchase() {
        // 真正的「刚订阅」必须保留：之前读到过失效状态，这次变成有效，
        // 这时弹权益提示才是对的。
        assert_eq!(
            subscription_reaction(true, false, true),
            SubscriptionReaction::BecameActive
        );
    }

    #[test]
    fn the_first_read_of_a_lapsed_subscription_still_stops_the_notify_channel() {
        // 首次取数就发现订阅已失效：通知通道确实不该建立，处置与「刚刚
        // 失效」一致，不受「是否首次读到」影响。
        assert_eq!(
            subscription_reaction(false, false, false),
            SubscriptionReaction::None
        );
        assert_eq!(
            subscription_reaction(true, true, false),
            SubscriptionReaction::BecameInactive
        );
    }

    #[test]
    fn an_unchanged_subscription_does_nothing() {
        // 状态没变就不做联动：每次轮询刷新都不该重复触发任何处置。
        assert_eq!(
            subscription_reaction(true, true, true),
            SubscriptionReaction::None
        );
        assert_eq!(
            subscription_reaction(false, false, false),
            SubscriptionReaction::None
        );
    }

    /// 门禁的口令输入框在聚焦期间把值搬进工作区草稿，提交前必须搬回来。
    ///
    /// 这条用例直接模拟「两次输入同样口令、确认框仍然聚焦就点提交」的
    /// 用户操作：不搬回草稿的话，校验拿到的是空串与新口令相比，必然报
    /// 「口令不同」。
    #[gpui::test]
    fn submitting_with_a_consistent_pair_does_not_report_a_password_mismatch(
        cx: &mut gpui::TestAppContext,
    ) {
        let Some(_) = vault_gate_fixture_dir(cx) else {
            return;
        };
        let (workspace, cx) = vault_gate_workspace(cx);
        workspace.update(cx, |workspace, cx| {
            workspace.vault_gate.stage = VaultGateStage::RequireSetup;
            // 新口令已经落在门禁状态里，确认口令还留在聚焦中的草稿里。
            workspace.vault_gate.new_password = "long-enough-password".to_string();
            workspace.focused_settings_input = Some(SettingsInput::VaultConfirmPassword);
            workspace.settings_input_draft = "long-enough-password".to_string();

            workspace.submit_vault_setup(cx);

            // 夹具没有登录用户的编号，提交会在派生前停下并报「操作失败」；
            // 关键是它不能报「口令不同」——两个框的内容本来就一样。
            assert_ne!(
                workspace.vault_gate.error.as_deref(),
                Some("settings_view.account.vault_password_mismatch"),
                "两个框内容一致时不得报口令不同"
            );
            assert_eq!(
                workspace.vault_gate.error.as_deref(),
                Some("settings_view.account.vault_operation_failed"),
                "口令一致时只能因为缺少账号编号而停下: {:?}",
                workspace.vault_gate.error
            );
        });
    }

    /// 方向键必须能移动门禁输入框里的光标。
    ///
    /// 门禁的按键路由原先只把非回车键交给 `handle_settings_input_key`，
    /// 而它只认 escape/enter/退格，方向键落到那里就被吞掉，光标因此
    /// 不动。这条用例直接走 `handle_vault_gate_key`，验证方向键确实把
    /// 选区往前挪。
    ///
    /// 用例必须先造出登录态：门禁的输入框只有在门禁真的挡住进入时才会
    /// 拿到 IME 目标，没有登录态时方向键找不到归属，落不到光标上。
    #[gpui::test]
    fn arrow_keys_move_the_caret_inside_the_gate_input(cx: &mut gpui::TestAppContext) {
        let Some(_) = vault_gate_fixture_dir(cx) else {
            return;
        };
        let (workspace, cx) = vault_gate_workspace(cx);
        let target = WorkspaceImeTarget::Settings(SettingsInput::VaultNewPassword);
        workspace.update(cx, |workspace, _cx| {
            workspace.account = Some(signed_in_account_state());
            workspace.vault_gate.stage = VaultGateStage::RequireSetup;
            workspace.focused_settings_input = Some(SettingsInput::VaultNewPassword);
            workspace.settings_input_draft = "abcdef".to_string();
            // 光标先落在末尾，再用左方向键退一格。
            workspace.set_ime_selection_from_anchor(target, 6, 6);
        });
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.handle_vault_gate_key(
                &KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("left").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                window,
                cx,
            );
        });
        workspace.read_with(cx, |workspace, cx| {
            assert_eq!(
                workspace.ime_selection_range_for_target(target, cx),
                Some(5..5),
                "方向键必须把光标往前挪一格"
            );
        });
    }

    /// 鼠标点击必须能把光标放到点击的位置。
    ///
    /// 门禁的输入框复用了共享的 `portable_password_input`，鼠标命中走
    /// `text_input_with_workspace_ime` 的既有通路：掩码输入按可见的圆点
    /// 数量换算回原文偏移。这条用例点击输入框左半边，验证光标落在前半段
    /// 而不是永远停在末尾。
    #[gpui::test]
    fn clicking_inside_the_gate_input_moves_the_caret(cx: &mut gpui::TestAppContext) {
        let Some(_) = vault_gate_fixture_dir(cx) else {
            return;
        };
        let (workspace, cx) = vault_gate_workspace(cx);
        let target = WorkspaceImeTarget::Settings(SettingsInput::VaultNewPassword);
        workspace.update(cx, |workspace, _cx| {
            workspace.account = Some(signed_in_account_state());
            workspace.vault_gate.stage = VaultGateStage::RequireSetup;
            workspace.focused_settings_input = Some(SettingsInput::VaultNewPassword);
            workspace.settings_input_draft = "abcdef".to_string();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let bounds = workspace.read_with(cx, |workspace, _| {
            workspace
                .text_input_anchors
                .get(target.anchor_id())
                .expect("门禁输入框必须已布局")
                .bounds
        });
        // 点在输入框靠左处：光标应落到靠前的位置，而不是留在末尾。
        let click = gpui::point(bounds.left() + px(4.0), bounds.center().y);
        cx.simulate_click(click, gpui::Modifiers::default());
        workspace.read_with(cx, |workspace, cx| {
            let range = workspace
                .ime_selection_range_for_target(target, cx)
                .expect("点击必须给出光标位置");
            assert!(
                range.start < 3,
                "点击输入框左侧后光标必须靠前,实际在 {:?}: {:?}",
                range,
                workspace.settings_input_draft
            );
        });
    }

    /// 明文与掩码两种渲染下，鼠标点击都必须落在点到的那个字符上。
    ///
    /// 加密口令的输入框带一个明文/掩码切换按钮，两种渲染的排布基准不同：
    /// 掩码的 `•` 占三个字节，明文一个字符占一个字节。命中换算若一律按
    /// 掩码基准量，就会把点击位置算成三分之一——20 个字符的口令只能点到
    /// 第 6 个。方向键与双击不走像素换算，所以它们看起来一直正常。
    ///
    /// 点击坐标取自输入框自己排布出来的字形位置，不写死字宽：字体或字号
    /// 一变，硬编码的坐标就会指向别的字符，用例也就失去意义。
    #[gpui::test]
    fn clicking_a_passphrase_lands_on_the_clicked_character(cx: &mut gpui::TestAppContext) {
        let Some(_) = vault_gate_fixture_dir(cx) else {
            return;
        };
        let (workspace, cx) = vault_gate_workspace(cx);
        let target = WorkspaceImeTarget::Settings(SettingsInput::VaultNewPassword);
        let password = "12345678901234567890";

        for visible in [false, true] {
            workspace.update(cx, |workspace, _cx| {
                workspace.account = Some(signed_in_account_state());
                workspace.vault_gate.stage = VaultGateStage::RequireSetup;
                workspace.vault_gate.dialog = Some(super::super::vault_gate::VaultDialog::Setup);
                workspace.focused_settings_input = Some(SettingsInput::VaultNewPassword);
                workspace.settings_input_draft = password.to_string();
                workspace.vault_gate.visible_inputs.clear();
                if visible {
                    workspace
                        .vault_gate
                        .toggle_input_visibility(SettingsInput::VaultNewPassword);
                }
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));

            // 第 12 个字符的字形位置，两种渲染都由输入框自己算出来。
            // 明文下它是第 12 个字节，掩码下是第 36 个字节：掩码的
            // `•` 占三个字节。
            let click_x = workspace.read_with(cx, |workspace, _| {
                let viewport = workspace.text_input_anchors.viewport(target.anchor_id());
                let byte = viewport
                    .byte_index_for_char_index(12)
                    .expect("输入框必须已排布");
                viewport
                    .position_for_byte_index(byte)
                    .expect("输入框必须已排布")
                    .x
            });
            let bounds = workspace.read_with(cx, |workspace, _| {
                workspace
                    .text_input_anchors
                    .get(target.anchor_id())
                    .expect("对话框输入框必须已布局")
                    .bounds
            });
            cx.simulate_click(
                gpui::point(click_x, bounds.center().y),
                gpui::Modifiers::default(),
            );
            workspace.read_with(cx, |workspace, cx| {
                let range = workspace
                    .ime_selection_range_for_target(target, cx)
                    .expect("点击必须给出光标位置");
                assert!(
                    (11..=12).contains(&range.start),
                    "visible={visible} 时点击第 12 个字符，光标必须落在那里，实际在 {:?}",
                    range
                );
            });
        }
    }

    /// 取消设置提示只是本次行为：不写任何持久标记。
    ///
    /// 用户没勾「下次不再弹」就取消，说明他下次还愿意被问——下次照旧弹。
    /// 写死了标记就等于替用户做了他没做的决定。
    #[gpui::test]
    fn cancelling_the_setup_prompt_without_checking_writes_no_marker(
        cx: &mut gpui::TestAppContext,
    ) {
        let Some(_) = vault_gate_fixture_dir(cx) else {
            return;
        };
        let (workspace, cx) = vault_gate_workspace(cx);
        workspace.update(cx, |workspace, cx| {
            let user_id = 4242i64;
            workspace.vault_gate.stage = VaultGateStage::RequireSetup;
            // 必须有账号编号：没有它就写不了标记，用例会因「写不进去」而
            // 假通过，拦不住「取消就写标记」这个错误实现。
            workspace.vault_gate.user_id = Some(user_id);
            workspace.vault_gate.dismiss_setup_prompt_checked = false;

            workspace.dismiss_vault_setup_prompt(cx);

            assert_eq!(
                workspace.vault_gate.stage,
                VaultGateStage::Skipped,
                "取消后必须放行,否则用户被卡在遮罩后面"
            );
            assert!(
                !workspace
                    .settings_store
                    .settings()
                    .vault
                    .setup_prompt_dismissed(user_id),
                "没勾「下次不再弹」就取消时不得写标记"
            );
        });
    }

    /// 点云同步开关时，先把用户的选择记下来，再引导补前提。
    ///
    /// 开关是用户自己做的一个选择，订阅与加密口令只是它生效的前提：
    /// 三件事是三件不同的事。用户勾了开关就是勾了，不该因为前提没就绪
    /// 就当用户没勾过——那样用户会以为刚才那下没点上，只能再点一次。
    ///
    /// 这条用例走「已订阅但还没设口令」这条路：引导是弹设置口令对话框，
    /// 不发网络请求，结果可断言。
    #[gpui::test]
    fn clicking_the_cloud_sync_toggle_records_the_intent_before_guiding(
        cx: &mut gpui::TestAppContext,
    ) {
        let Some(_) = vault_gate_fixture_dir(cx) else {
            return;
        };
        let (workspace, cx) = vault_gate_workspace(cx);
        workspace.update(cx, |workspace, cx| {
            let user_id = 4242i64;
            workspace.vault_gate.user_id = Some(user_id);
            // 已订阅：这样分派会落到「还没设口令」那一档，而不是付费墙。
            workspace.payment.subscription_status = Some(taim_member::SubscriptionStatusPayload {
                active: true,
                start_at: None,
                end_at: None,
            });
            // 服务端还没初始化 vault：口令这一档缺了，正是要引导的那一档。
            workspace.vault_gate.status = Some(e2ee_vault::VaultStatus::NotInitialized);
            workspace.vault_gate.stage = VaultGateStage::RequireSetup;

            workspace.handle_vault_cloud_sync_click(cx);

            // 用户的选择必须已经记下来了：这是这次点击真正完成的事。
            assert!(
                workspace
                    .settings_store
                    .settings()
                    .vault
                    .cloud_sync_enabled(user_id),
                "点开关必须先把用户的选择记下来,不能因为前提没就绪就当用户没勾过"
            );
            // 引导照旧要给：勾上不等于已经是 Pro 权益，也不等于已设口令。
            assert_eq!(
                workspace.vault_gate.dialog,
                Some(VaultDialog::Setup),
                "缺口令时仍要引导用户去设口令"
            );
        });
    }

    /// 前提没就绪时不得发起同步。
    ///
    /// 服务端会拒写没有订阅资格的上传，提前同步只会得到一串无意义的失败，
    /// 还可能反复推通知。同步必须等前提齐了再由兑现那一步发起。
    ///
    /// 三条数据线各自都会让同步不成立，缺哪条都一样：只测其中一条会
    /// 漏掉「另外两条各自单独缺失也照样能同步」的错误实现。
    #[test]
    fn the_sync_needs_every_prerequisite_to_start() {
        // 三条线同时成立才同步。表里的每一行都只缺一条，用完整组合做对照。
        let cases = [
            (false, true, true, false, "没订阅"),
            (true, false, true, false, "没设口令"),
            (true, true, false, false, "本机没解锁"),
            (false, false, false, false, "三条全缺"),
            (true, true, true, true, "三条齐备"),
        ];
        for (subscribed, initialized, unlocked, expected, case) in cases {
            assert_eq!(
                cloud_sync_prerequisites_met(subscribed, initialized, unlocked),
                expected,
                "{case} 这一档的判定不对"
            );
        }
    }

    /// 勾了「下次不再弹」并取消：要记住，且只记这一个账号。
    ///
    /// 标记按账号维度存：账号 A 勾过不该替账号 B 吞掉提醒。
    #[gpui::test]
    fn checking_the_dismiss_box_records_the_account(cx: &mut gpui::TestAppContext) {
        let Some(_) = vault_gate_fixture_dir(cx) else {
            return;
        };
        let (workspace, cx) = vault_gate_workspace(cx);
        workspace.update(cx, |workspace, cx| {
            let user_id = 4242i64;
            workspace.vault_gate.stage = VaultGateStage::RequireSetup;
            workspace.vault_gate.user_id = Some(user_id);
            workspace.vault_gate.dismiss_setup_prompt_checked = true;

            workspace.dismiss_vault_setup_prompt(cx);

            let vault = &workspace.settings_store.settings().vault;
            assert!(
                vault.setup_prompt_dismissed(user_id),
                "勾选后取消必须记住该账号"
            );
            assert!(
                !vault.setup_prompt_dismissed(user_id + 1),
                "标记不得波及其它账号"
            );
        });
    }

    /// 取消时要把口令输入里的内容清掉：用户没打算设，内存里不该留它。
    #[gpui::test]
    fn cancelling_the_setup_prompt_clears_the_password_inputs(
        cx: &mut gpui::TestAppContext,
    ) {
        let Some(_) = vault_gate_fixture_dir(cx) else {
            return;
        };
        let (workspace, cx) = vault_gate_workspace(cx);
        workspace.update(cx, |workspace, cx| {
            workspace.vault_gate.stage = VaultGateStage::RequireSetup;
            workspace.vault_gate.new_password = "long-enough-password".to_string();
            workspace.vault_gate.confirm_password = "long-enough-password".to_string();

            workspace.dismiss_vault_setup_prompt(cx);

            assert!(
                workspace.vault_gate.new_password.is_empty(),
                "取消后不得留下新口令的副本"
            );
            assert!(
                workspace.vault_gate.confirm_password.is_empty(),
                "取消后不得留下确认口令的副本"
            );
        });
    }

    /// 跳过解锁提示：放行，并清掉内存里的解锁口令。
    ///
    /// 用户没打算解锁，内存里不该留着口令副本。
    #[gpui::test]
    fn dismissing_the_unlock_prompt_clears_the_password_input(
        cx: &mut gpui::TestAppContext,
    ) {
        let Some(_) = vault_gate_fixture_dir(cx) else {
            return;
        };
        let (workspace, cx) = vault_gate_workspace(cx);
        workspace.update(cx, |workspace, cx| {
            workspace.vault_gate.stage = VaultGateStage::RequireUnlock;
            workspace.vault_gate.unlock_password = "long-enough-password".to_string();

            workspace.dismiss_vault_unlock_prompt(cx);

            assert_eq!(
                workspace.vault_gate.stage,
                VaultGateStage::Skipped,
                "跳过后必须放行,否则用户被卡在遮罩后面"
            );
            assert!(
                workspace.vault_gate.unlock_password.is_empty(),
                "跳过后不得留下解锁口令的副本"
            );
        });
    }

    /// 跳过解锁提示不写「下次不再弹」标记。
    ///
    /// 那个设置只管设置提示：钥匙串缓存确实缺失、数据确实读不了，解锁
    /// 提示每次冷启动都成立。写个标记说「不再问」会让用户以为数据还能读。
    #[gpui::test]
    fn dismissing_the_unlock_prompt_writes_no_marker(cx: &mut gpui::TestAppContext) {
        let Some(_) = vault_gate_fixture_dir(cx) else {
            return;
        };
        let (workspace, cx) = vault_gate_workspace(cx);
        workspace.update(cx, |workspace, cx| {
            let user_id = 4242i64;
            workspace.vault_gate.stage = VaultGateStage::RequireUnlock;
            workspace.vault_gate.user_id = Some(user_id);
            workspace.vault_gate.dismiss_setup_prompt_checked = true;

            workspace.dismiss_vault_unlock_prompt(cx);

            assert!(
                !workspace
                    .settings_store
                    .settings()
                    .vault
                    .setup_prompt_dismissed(user_id),
                "跳过解锁不得写「下次不再弹」标记"
            );
        });
    }

    /// 装上进程期运行时与 HTTP 客户端。
    ///
    /// 工作区启动时若钥匙串里有会话，会预取商品目录；那个任务要进程期的
    /// Tokio 运行时与 HTTP 客户端。测试进程里没人装过它们，任务一旦被
    /// 调度就 panic，整个用例跟着失败——而且失败与否取决于机器的钥匙串
    /// 里有没有会话，测试结果因此不可复现。
    ///
    /// 装一份与 `main.rs` 同源的即可：请求不会真的发出去（用例不碰网络），
    /// 但运行时与客户端存在，任务能跑到「拿不到结果」那一步。
    use super::super::test_support::install_test_runtime;

    /// 把用例放进便携子进程，避免工作区存储污染用户设置。
    ///
    /// 返回 `None` 表示当前进程是父进程：用例此时已经由子进程验证过了。
    fn vault_gate_fixture_dir(cx: &mut gpui::TestAppContext) -> Option<std::path::PathBuf> {
        let executable = std::env::current_exe().unwrap();
        let fixture_key = "TAIM_VAULT_GATE_TEST_DIR";
        if let Some(fixture_dir) = std::env::var_os(fixture_key) {
            let fixture_dir = std::path::PathBuf::from(fixture_dir);
            assert!(default_settings_path().starts_with(&fixture_dir));
            return Some(fixture_dir);
        }
        let directory = tempfile::tempdir_in(executable.parent().unwrap()).unwrap();
        let child = directory.path().join(executable.file_name().unwrap());
        std::fs::hard_link(&executable, &child).unwrap();
        std::fs::write(directory.path().join("portable"), []).unwrap();
        let output = std::process::Command::new(child)
            .arg(cx.test_function_name().unwrap())
            .arg("--nocapture")
            .env(fixture_key, directory.path())
            .env_remove("APPIMAGE")
            .current_dir(directory.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        None
    }

    /// 造一个已登录的账号状态。
    ///
    /// 门禁的输入框只有在门禁真的挡住进入时才会拿到 IME 目标，而门禁只对
    /// 登录用户生效：没有登录态时方向键找不到归属，光标也动不了。
    ///
    /// 会话直接写进内存句柄，不碰钥匙串：测试不能污染用户自己的登录态。
    fn signed_in_account_state() -> super::super::member::AccountState {
        let state = super::super::member::AccountState::try_load()
            .expect("账号配置必须能从环境解析");
        let now = chrono::Utc::now();
        *state.session_handle().borrow_mut() = Some(taim_member::AccountSession {
            token: zeroize::Zeroizing::new("test-token".to_string()),
            refresh_token: None,
            expires_at: now + chrono::Duration::hours(1),
            issued_at: now,
            tenant_id: 1,
        });
        state
    }

    /// 建一个隔离的工作区实体。
    fn vault_gate_workspace(
        cx: &mut gpui::TestAppContext,
    ) -> (
        gpui::Entity<super::super::WorkspaceApp>,
        &mut gpui::VisualTestContext,
    ) {
        install_test_runtime();
        let settings_path = default_settings_path();
        let mut settings = SettingsStore::load_from_path(settings_path).unwrap();
        settings.settings_mut().ssh_config.auto_load_hosts = false;
        settings.settings_mut().onboarding_completed = true;
        settings.save().unwrap();
        cx.executor().allow_parking();
        let (shell, cx) = cx.add_window_view(|window, cx| {
            let workspace = cx.new(|cx| WorkspaceApp::new(window, cx, None, None).unwrap());
            crate::workspace::window_shell::WorkspaceWindowShell::new(workspace, window, cx)
        });
        let workspace = shell.read_with(cx, |shell, _| shell.session_entity());
        (workspace, cx)
    }
}
