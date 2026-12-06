// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 加密口令门禁的工作区级状态。
//!
//! 门禁的判定只有三条路径，且三条都要过：
//!
//! - 路径一：首次登录 → `run_sign_in` 成功后查 vault 状态；
//! - 路径二：冷启动恢复会话 → `restore_persisted_session` 之后查 vault 状态；
//! - 路径三：解锁后钥匙串缓存缺失 → 回到解锁页。
//!
//! 本模块只持有**状态**与**口令输入**，不发起网络请求，也不管钥匙串。
//! 网络与钥匙串的编排在 [`super::member`] 侧完成，避免两处各写一遍。

use e2ee_vault::VaultStatus;
use oxideterm_gpui_settings_view::SettingsInput;
use zeroize::{Zeroize, Zeroizing};

/// 加密口令门禁的阶段。
///
/// 门禁遮罩与设置页共用这一组阶段：两边看到的是同一个事实的两面，
/// 分开两套判定会让遮罩说「已启用」而设置页说「未启用」。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum VaultGateStage {
    /// 尚未判定：还没有拿到用户编号，或还没发出状态查询。
    ///
    /// 这个阶段**不挡住应用**——还没有结论可依据，用一个空遮罩盖住界面
    /// 只会让用户看着一张卡片却什么都做不了。
    Undetermined,
    /// 正在查询 vault 状态。
    ///
    /// 查询在后台跑，界面照常可用：等待期不是门禁。
    Checking,
    /// vault 未初始化：必须设置加密口令，不可跳过。
    RequireSetup,
    /// vault 已初始化，但钥匙串没有数据密钥缓存：需要用户输入口令解锁。
    RequireUnlock,
    /// 已解锁：持有数据密钥，可以进入应用。
    Unlocked,
    /// 用户明确选择不启用 E2EE：跳过门禁，数据沿用既有的本地加密机制。
    ///
    /// 这个阶段与 [`Self::Unlocked`] 的区别在于**没有数据密钥**：本地数据
    /// 由设备密钥保护，不是 `encryption_key`。
    Skipped,
    /// 查询失败。此时**不挡住应用**：网络失败不该让用户永久进不去，
    /// 失败要可见且可重试，但不该把用户锁在外面。
    Failed,
}

/// 重置保险箱的确认阶段。
///
/// 三道确认各自是一个阶段，顺序固定：不可逆告知 → 身份层复核 → 手打
/// 确认短语。合并成一个对话框会让用户在一屏之内连点三次，把三道确认
/// 退化成一次点击。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum VaultResetStage {
    /// 尚未开始重置流程。
    Idle,
    /// 第一道：不可逆告知。告知「云端与本机数据将被永久删除」。
    Warning,
    /// 第二道：身份层复核。重新走一次 Apple 登录（Face ID）。
    Reauth,
    /// 第三道：手打确认短语。
    Confirmation,
}

/// 重置保险箱的确认短语。
///
/// **协议字面量**，客户端与服务端使用同一份，不随界面语言变化——它不是
/// 文案而是协议的一部分。服务端会独立再校验一次：客户端的判断不可信。
pub(in crate::workspace) const VAULT_RESET_CONFIRMATION: &str = "delete-all-my-data";

/// 加密口令的强度下限。
///
/// 与应用锁的 6 位不同：加密口令是数据密钥的唯一来源，失口令等于数据永久
/// 不可恢复，因此下限更高。
pub(in crate::workspace) const VAULT_PASSWORD_MINIMUM_LENGTH: usize = 8;

/// 门禁状态与口令输入。
pub(in crate::workspace) struct VaultGateState {
    /// 当前阶段。
    pub(in crate::workspace) stage: VaultGateStage,
    /// 当前账号的用户编号。`None` 表示还没取到——此时不能查钥匙串，
    /// 也不能确定登出时该清哪三项。
    pub(in crate::workspace) user_id: Option<i64>,
    /// 服务端报告的 vault 状态。
    pub(in crate::workspace) status: Option<VaultStatus>,
    /// 服务端当前的 vault 版本号。
    ///
    /// 写端点要带它做 CAS（`If-Match`），版本落后时服务端按冲突拒绝。
    /// 它随每次写成功递增——改密后必须更新，否则下一次写入会被自己的旧
    /// 版本号挡住。
    pub(in crate::workspace) vault_version: u32,
    /// 新设的加密口令。
    ///
    /// 派生完成后立即丢弃：`Zeroizing` 保证离开作用域时被覆盖。
    pub(in crate::workspace) new_password: String,
    /// 新设口令的确认输入。
    pub(in crate::workspace) confirm_password: String,
    /// 解锁用的现有口令。
    pub(in crate::workspace) unlock_password: String,
    /// 改密用的现有口令。
    ///
    /// 改密要旧口令解开私钥，新口令只用于重新封装——两者不能互替。
    pub(in crate::workspace) current_password: String,
    /// 错误提示的 i18n 键（不含前缀）。
    pub(in crate::workspace) error: Option<String>,
    /// 请求在途。用于避免重复提交。
    pub(in crate::workspace) pending: bool,
    /// 正在以明文显示的口令输入框。
    ///
    /// 加密口令没有任何地方留存，输错就再也找不回来，用户要能核对刚输入
    /// 的内容。默认掩码显示，按下眼睛才明文。
    pub(in crate::workspace) visible_inputs: std::collections::HashSet<SettingsInput>,
    /// 「下次不再弹」勾选框当前是否勾上。
    ///
    /// 勾选状态是**独立的持久设置**，不是「取消」的副产物：用户没勾就取消
    /// 只表示这一次不设，下次照旧弹。持久化落在工作区设置里，按账号维度
    /// 隔离——账号 A 勾过不该替账号 B 吞掉提醒。
    pub(in crate::workspace) dismiss_setup_prompt_checked: bool,
    /// 设置页里打开着的加密口令对话框。
    ///
    /// 遮罩门禁与设置页共用同一批口令输入框，但两者的可见性由不同的
    /// 东西决定：遮罩由阶段驱动，设置页由这个对话框驱动。
    pub(in crate::workspace) dialog: Option<VaultDialog>,
    /// 重置保险箱的当前阶段。
    ///
    /// 与 [`Self::dialog`] 分开：重置是一串阶段，不是一个对话框形态。
    /// 解锁提示页与设置页都能发起重置，两处共用这一个阶段机。
    pub(in crate::workspace) reset_stage: VaultResetStage,
    /// 重置保险箱的确认短语输入。
    ///
    /// 短语本身不是秘密，但它是破坏性操作的最后一道闸门，关闭时清空：
    /// 留在内存里等于让下一次误触少打一串字。
    pub(in crate::workspace) reset_confirmation: String,
    /// 设口令成功后要顺带打开云同步开关。
    ///
    /// 只在用户从云同步开关走到设口令对话框时置位：从 E2EE 卡片直接点
    /// 「设置加密口令」不该顺带把数据推上云——那是另一个决定。
    ///
    /// 设口令失败时清掉：没设成功就没有可同步的凭据，留着这个标记会让
    /// 下一次无关的设口令动作替用户打开开关。
    pub(in crate::workspace) enable_cloud_sync_after_setup: bool,
}

/// 设置页里的加密口令对话框。
///
/// 三种形态对应三个入口：启用、修改、重新解锁。它们共用口令输入框，
/// 区别只在要几个框、提交时走哪条协议。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum VaultDialog {
    /// 首次启用：设置加密口令并初始化 vault。
    Setup,
    /// 修改加密口令：旧口令 + 新口令 + 确认。
    ChangePassword,
    /// 重新解锁：用现有口令换出数据密钥。
    Unlock,
}

impl Default for VaultGateState {
    fn default() -> Self {
        Self {
            stage: VaultGateStage::Undetermined,
            user_id: None,
            status: None,
            vault_version: 0,
            new_password: String::new(),
            confirm_password: String::new(),
            unlock_password: String::new(),
            current_password: String::new(),
            error: None,
            pending: false,
            visible_inputs: std::collections::HashSet::new(),
            dismiss_setup_prompt_checked: false,
            dialog: None,
            reset_stage: VaultResetStage::Idle,
            reset_confirmation: String::new(),
            enable_cloud_sync_after_setup: false,
        }
    }
}

impl VaultGateState {
    /// 清空三个口令输入并覆盖其内存。
    ///
    /// 口令不得以普通 `String` 长期驻留：派生完成后必须立即丢弃副本。
    fn clear_passwords(&mut self) {
        self.new_password.zeroize();
        self.new_password.clear();
        self.confirm_password.zeroize();
        self.confirm_password.clear();
        self.unlock_password.zeroize();
        self.unlock_password.clear();
        self.current_password.zeroize();
        self.current_password.clear();
        // 口令已经作废，明文显示没有意义：切回掩码。
        self.visible_inputs.clear();
    }

    /// 记录一次失败尝试。
    ///
    /// 失败提示不区分「口令错」与「密文被篡改」——区分开会给攻击者一个
    /// 区分口令正确性的侧信道。
    pub(in crate::workspace) fn note_unlock_failure(&mut self) {
        self.error = Some("settings_view.account.vault_unlock_failed".to_string());
    }
    /// 记录一次可重试的操作失败。
    pub(in crate::workspace) fn note_operation_failure(&mut self) {
        self.error = Some("settings_view.account.vault_operation_failed".to_string());
    }

    /// 某个口令输入框当前是否以明文显示。
    pub(in crate::workspace) fn input_visible(&self, input: SettingsInput) -> bool {
        self.visible_inputs.contains(&input)
    }

    /// 切换某个口令输入框的明文显示。
    pub(in crate::workspace) fn toggle_input_visibility(&mut self, input: SettingsInput) {
        if !self.visible_inputs.remove(&input) {
            self.visible_inputs.insert(input);
        }
    }

    /// 校验新设口令的强度与一致性。
    ///
    /// 返回 `Err` 时错误键已写进 [`Self::error`]，调用方只需渲染。
    pub(in crate::workspace) fn validate_new_password(&mut self) -> Result<(), ()> {
        if self.new_password.chars().count() < VAULT_PASSWORD_MINIMUM_LENGTH {
            self.error = Some("settings_view.account.vault_password_too_weak".to_string());
            return Err(());
        }
        if self.new_password != self.confirm_password {
            self.error = Some("settings_view.account.vault_password_mismatch".to_string());
            return Err(());
        }
        self.error = None;
        Ok(())
    }

    /// 取走新设口令，交给派生流程。
    ///
    /// 取走的是**唯一**一份副本：调用方负责在派生完成后让 `Zeroizing` 覆盖它。
    pub(in crate::workspace) fn take_new_password(&mut self) -> Zeroizing<String> {
        let password = Zeroizing::new(std::mem::take(&mut self.new_password));
        self.confirm_password.zeroize();
        self.confirm_password.clear();
        // 口令已经交出去，明文显示没有意义：切回掩码。
        self.visible_inputs.clear();
        password
    }

    /// 取走解锁口令，交给派生流程。
    pub(in crate::workspace) fn take_unlock_password(&mut self) -> Zeroizing<String> {
        let password = Zeroizing::new(std::mem::take(&mut self.unlock_password));
        // 口令已经交出去，明文显示没有意义：切回掩码。
        self.visible_inputs.clear();
        password
    }

    /// 取走改密用的旧口令。
    ///
    /// 与新口令分开取走：改密要旧口令解开私钥、新口令重新封装，两者同时
    /// 交出去会让人以为可以用新口令解旧私钥。
    pub(in crate::workspace) fn take_current_password(&mut self) -> Zeroizing<String> {
        Zeroizing::new(std::mem::take(&mut self.current_password))
    }

    /// 改密前的额外校验：旧口令不能为空。
    ///
    /// 旧口令为空时服务端会报「口令错误」，但那是密码学失败而不是输入缺失，
    /// 两者的处置不同：后者要用户补输入，前者要用户重输。
    pub(in crate::workspace) fn validate_current_password(&mut self) -> Result<(), ()> {
        if self.current_password.is_empty() {
            self.error = Some("settings_view.account.vault_current_password_required".to_string());
            return Err(());
        }
        self.error = None;
        Ok(())
    }

    /// 开启重置流程：从不可逆告知开始。
    ///
    /// 从第一道确认起步而不是直接跳到打短语：三道确认少一道就可能被误触
    /// 或被静默执行，见 `taim-doc/鉴权和用户数据加密/端到端加密/detail/重置保险箱.md` §4。
    pub(in crate::workspace) fn begin_vault_reset(&mut self) {
        self.reset_stage = VaultResetStage::Warning;
        self.reset_confirmation.clear();
        self.error = None;
    }

    /// 推进到下一道确认。
    ///
    /// 阶段只前进不后退：用户可以随时取消重来，但不能让阶段倒退把已经
    /// 过的确认又过一遍。
    pub(in crate::workspace) fn advance_vault_reset(&mut self) {
        self.reset_stage = match self.reset_stage {
            VaultResetStage::Warning => VaultResetStage::Reauth,
            VaultResetStage::Reauth => VaultResetStage::Confirmation,
            VaultResetStage::Confirmation | VaultResetStage::Idle => self.reset_stage,
        };
        self.error = None;
    }

    /// 结束重置流程，回到未开始状态。
    ///
    /// 确认短语一并清掉：留在内存里等于让下一次误触少打一串字。
    pub(in crate::workspace) fn cancel_vault_reset(&mut self) {
        self.reset_stage = VaultResetStage::Idle;
        self.reset_confirmation.clear();
        self.error = None;
    }

    /// 校验确认短语与协议字面量完全一致。
    ///
    /// 完全一致，不做大小写折叠也不去掉空白：短语的作用是让用户确认
    /// 自己读到了那句话，折算过就不是那句话了。
    pub(in crate::workspace) fn validate_reset_confirmation(&mut self) -> Result<(), ()> {
        if self.reset_confirmation != VAULT_RESET_CONFIRMATION {
            self.error = Some("settings_view.account.vault_reset_confirmation_mismatch".to_string());
            return Err(());
        }
        self.error = None;
        Ok(())
    }
}

impl Drop for VaultGateState {
    fn drop(&mut self) {
        self.clear_passwords();
    }
}

/// 门禁阶段是否允许进入应用。
///
/// 门禁只在**结论要求用户动作**时挡住：`RequireSetup` 与 `RequireUnlock`
/// 表示服务端已经给出了确定结论——要么必须设口令，要么必须解锁，这两条
/// 路径挡住才守得住「启用 E2EE 的账号必须走完口令流程」这条约束。
///
/// `Undetermined` 与 `Checking` 是**尚未得出结论**：后台还在查 vault 状态，
/// 此时挡住等于用一段网络等待把用户锁在应用外面。`Failed` 是**查不出
/// 结论**：网络失败不该让用户永久进不去，它降级为非阻塞提示，用户可以
/// 继续用应用，之后再重试。
///
/// `Unlocked` 与 `Skipped` 放行——后者是用户自己选的「不启用 E2EE」，
/// 不是绕过。
pub(in crate::workspace) fn vault_gate_allows_entry(stage: VaultGateStage) -> bool {
    !matches!(
        stage,
        VaultGateStage::RequireSetup | VaultGateStage::RequireUnlock
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_stages_demanding_a_password_block_entry() {
        // 结论要求用户动作的两档必须挡住：放行等于让「启用 E2EE 的账号
        // 必须走完口令流程」这条约束存在绕过路径。
        for stage in [VaultGateStage::RequireSetup, VaultGateStage::RequireUnlock] {
            assert!(
                !vault_gate_allows_entry(stage),
                "{stage:?} 必须挡住,不能放行进入应用"
            );
        }
    }

    #[test]
    fn the_waiting_and_failed_stages_do_not_lock_the_user_out() {
        // 还没查出结论（后台在查）与查不出结论（网络失败）都不该挡住用户：
        // 前者是用一段网络等待锁人，后者会让用户永久进不去。
        for stage in [
            VaultGateStage::Undetermined,
            VaultGateStage::Checking,
            VaultGateStage::Failed,
            VaultGateStage::Unlocked,
            // 用户自己选择不启用 E2EE，这是他做的决定，不是绕过。
            VaultGateStage::Skipped,
        ] {
            assert!(
                vault_gate_allows_entry(stage),
                "{stage:?} 不该挡住进入应用"
            );
        }
    }

    #[test]
    fn a_short_password_is_rejected() {
        let mut state = VaultGateState::default();
        state.new_password = "short12".to_string();
        state.confirm_password = "short12".to_string();
        assert!(state.validate_new_password().is_err());
        assert_eq!(
            state.error.as_deref(),
            Some("settings_view.account.vault_password_too_weak")
        );
    }

    #[test]
    fn mismatched_passwords_are_rejected() {
        let mut state = VaultGateState::default();
        state.new_password = "long-enough-password".to_string();
        state.confirm_password = "long-enough-passwore".to_string();
        assert!(state.validate_new_password().is_err());
        assert_eq!(
            state.error.as_deref(),
            Some("settings_view.account.vault_password_mismatch")
        );
    }

    #[test]
    fn a_consistent_long_password_is_accepted() {
        let mut state = VaultGateState::default();
        state.new_password = "long-enough-password".to_string();
        state.confirm_password = "long-enough-password".to_string();
        assert!(state.validate_new_password().is_ok());
        assert!(state.error.is_none());
    }

    #[test]
    fn taking_the_new_password_clears_the_confirmation() {
        // 确认输入必须随口令一起失效:留着它等于在内存里多留一份口令副本。
        let mut state = VaultGateState::default();
        state.new_password = "long-enough-password".to_string();
        state.confirm_password = "long-enough-password".to_string();
        let taken = state.take_new_password();
        assert_eq!(&*taken, "long-enough-password");
        assert!(state.new_password.is_empty());
        assert!(state.confirm_password.is_empty());
    }

    #[test]
    fn the_unlock_failure_message_does_not_distinguish_the_cause() {
        // 「口令错」与「密文被篡改」必须给同一句提示:区分开等于给攻击者
        // 一个判断口令是否正确的侧信道。
        let mut state = VaultGateState::default();
        state.note_unlock_failure();
        assert_eq!(
            state.error.as_deref(),
            Some("settings_view.account.vault_unlock_failed")
        );
    }

    #[test]
    fn the_reset_flow_walks_through_the_three_confirmations_in_order() {
        // 三道确认的顺序是协议的一部分:不可逆告知 → 身份层复核 → 手打短语。
        // 少了任何一道,破坏性操作就可能被误触或被静默执行。
        let mut state = VaultGateState::default();
        state.begin_vault_reset();
        assert_eq!(state.reset_stage, VaultResetStage::Warning);

        state.advance_vault_reset();
        assert_eq!(state.reset_stage, VaultResetStage::Reauth);

        state.advance_vault_reset();
        assert_eq!(state.reset_stage, VaultResetStage::Confirmation);

        // 短语阶段之后不得再往前推:没有第四道确认。
        state.advance_vault_reset();
        assert_eq!(state.reset_stage, VaultResetStage::Confirmation);
    }

    #[test]
    fn only_the_exact_confirmation_phrase_is_accepted() {
        // 短语是协议字面量,不是文案:大小写不同、多一个空格、少一个字符
        // 都不算通过。折算过就不是用户读到的那句话了。
        let mut state = VaultGateState::default();
        state.reset_confirmation = "Delete-All-My-Data".to_string();
        assert!(state.validate_reset_confirmation().is_err());
        assert_eq!(
            state.error.as_deref(),
            Some("settings_view.account.vault_reset_confirmation_mismatch")
        );

        state.reset_confirmation = "delete-all-my-data ".to_string();
        assert!(state.validate_reset_confirmation().is_err());

        state.reset_confirmation = VAULT_RESET_CONFIRMATION.to_string();
        assert!(state.validate_reset_confirmation().is_ok());
        assert!(state.error.is_none());
    }

    #[test]
    fn cancelling_the_reset_clears_the_confirmation_phrase() {
        // 取消后短语必须消失:留着它等于让下一次误触少打一串字。
        let mut state = VaultGateState::default();
        state.begin_vault_reset();
        state.reset_confirmation = VAULT_RESET_CONFIRMATION.to_string();

        state.cancel_vault_reset();

        assert_eq!(state.reset_stage, VaultResetStage::Idle);
        assert!(state.reset_confirmation.is_empty());
    }
}
