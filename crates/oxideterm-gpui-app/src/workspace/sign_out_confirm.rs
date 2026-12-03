// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 登出确认弹窗的状态。
//!
//! 两类用户的确认文案必须不同：
//!
//! - 订阅用户：本地数据删除后**可从云端重下**，不告知「永久丢失」；
//! - 免费用户：数据只在本地，云端没有副本，删除即**永久丢失**。
//!
//! 共用一句会两头出错：对订阅用户误报丢失，对免费用户轻描淡写。
//!
//! 订阅资格的判定读 AI 余额的发放批次——vault 资格与 AI 余额共用同一批次
//! （见 E2EE 执行文档 §阶段 C），不另建独立的资格来源。

/// 登出确认弹窗是否打开。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum SignOutConfirmState {
    /// 不显示弹窗。
    Closed,
    /// 显示弹窗；字段记的是打开那一刻的资格判定。
    Open {
        /// 该账号是否有云端副本。
        has_cloud_copy: bool,
    },
}

impl Default for SignOutConfirmState {
    fn default() -> Self {
        Self::Closed
    }
}

impl SignOutConfirmState {
    /// 打开弹窗。
    pub(in crate::workspace) fn open(has_cloud_copy: bool) -> Self {
        Self::Open { has_cloud_copy }
    }

    /// 该账号是否有云端副本。
    pub(in crate::workspace) fn has_cloud_copy(&self) -> bool {
        matches!(self, Self::Open { has_cloud_copy: true })
    }

    /// 关闭弹窗。
    pub(in crate::workspace) fn close(&mut self) {
        *self = Self::Closed;
    }
}

/// 判断账号是否有有效的订阅发放批次。
///
/// 依据是「同一批次的余额发放」：有 `SUBSCRIPTION` 来源的批次说明订阅生效，
/// 数据会上传到云端；只有 `PERMANENT` 批次说明是免费档。
///
/// 批次过期也算有云端副本：云端数据在订阅失效后仍然保留（阶段 C 的
/// 「云端数据保留期：永久保留，直到用户主动删除」），过期用户仍能取回。
/// 余额耗尽则不再有新的上传，同样按有云端副本处理。
///
/// 读不到数据时按免费用户处理：告知用户「云端没有副本」比告知「云端有
/// 副本」更安全——前者让用户先去备份，后者的错误会让用户以为数据还在。
pub(in crate::workspace) fn has_active_subscription_grant(
    grants: &[taim_member::BalanceGrantPayload],
) -> bool {
    grants
        .iter()
        .any(|grant| grant.source_type.eq_ignore_ascii_case("SUBSCRIPTION"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn grant(source_type: &str, status: &str, remaining: &str) -> taim_member::BalanceGrantPayload {
        taim_member::BalanceGrantPayload {
            id: 1,
            currency: "CNY".to_string(),
            source_type: source_type.to_string(),
            product_key: String::new(),
            grant_amount: Decimal::from_str("100").unwrap(),
            used_amount: Decimal::ZERO,
            remaining_amount: Decimal::from_str(remaining).unwrap(),
            expires_at: None,
            status: status.to_string(),
            create_time: None,
            used_percent: None,
        }
    }

    #[test]
    fn a_subscription_grant_means_the_account_has_a_cloud_copy() {
        let grants = vec![grant("SUBSCRIPTION", "ACTIVE", "100")];
        assert!(has_active_subscription_grant(&grants));
    }

    #[test]
    fn a_permanent_grant_only_means_a_free_account() {
        // 免费档只有永久发放批次，没有订阅批次。
        let grants = vec![grant("PERMANENT", "ACTIVE", "100")];
        assert!(!has_active_subscription_grant(&grants));
    }

    #[test]
    fn an_expired_subscription_grant_still_counts_as_a_cloud_copy() {
        // 订阅已过期：云端数据仍在（阶段 C 的保留期规则），用户仍能取回。
        let grants = vec![grant("SUBSCRIPTION", "EXPIRED", "100")];
        assert!(has_active_subscription_grant(&grants));
    }

    #[test]
    fn an_exhausted_subscription_grant_still_counts_as_a_cloud_copy() {
        // 余额用完不再有新的上传，但已上传的数据仍在云端。
        let grants = vec![grant("SUBSCRIPTION", "ACTIVE", "0")];
        assert!(has_active_subscription_grant(&grants));
    }

    #[test]
    fn no_grants_means_a_free_account() {
        assert!(!has_active_subscription_grant(&[]));
    }

    #[test]
    fn the_confirm_state_tracks_whether_a_cloud_copy_exists() {
        let mut state = SignOutConfirmState::default();
        assert_eq!(state, SignOutConfirmState::Closed);
        state = SignOutConfirmState::open(true);
        assert!(state.has_cloud_copy());
        state.close();
        assert!(!state.has_cloud_copy());
    }
}
