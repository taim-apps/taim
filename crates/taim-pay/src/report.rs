//! 交易上报与「上报成功后才结束交易」的时序契约。
//!
//! 这是整个客户端里**唯一一处由客户端承担可靠性责任**的地方：
//! `finish()` 必须在上报成功后调用。
//!
//! - 先 finish 再上报：上报失败时这笔交易再也不会被 StoreKit 重新投递，
//!   用户付了钱拿不到余额，且客户端已无 JWS 可补。
//! - 上报失败则不 finish：让 StoreKit 在下次 `Transaction.updates` 里重新投递，
//!   客户端再报一次。后端的幂等（订单的事务 ID 唯一键 + 发放批次唯一键）
//!   保证重复上报不重复发放。

use std::future::Future;

use handle_api_client::ApiClient;
use handle_api_client::ApiError;
use serde::{Deserialize, Serialize};

use crate::config::PayConfig;
use crate::error::PayError;

/// 待上报的交易。
///
/// 抽象出 StoreKit 的 `Transaction`，让上报时序能在没有 StoreKit 运行时的
/// 环境里被测。真实实现见 [`crate::apple::storekit::StoreKitTransaction`]。
#[async_trait::async_trait]
pub trait PendingTransaction: Send + Sync {
    /// 交易的 JWS 串；上报给后端的唯一凭据。
    fn jws(&self) -> &str;

    /// 交易的平台编号。
    ///
    /// 只用于日志与诊断：JWS 每次签发都不同（Apple 带随机 nonce），
    /// 靠它比对无法判断「是不是同一笔交易被重投」。
    fn transaction_id(&self) -> &str;

    /// 结束交易，让 StoreKit 不再重复投递。
    ///
    /// 必须是**异步**的：StoreKit 的 `finish()` 是阻塞式 FFI，
    /// 在 GUI 主线程上调用会直接返回 `NotSupported`（主 actor 无法在等待期间运行）。
    /// 实现方要把它挪到工作线程上执行。
    async fn finish(&self) -> Result<(), PayError>;
}

/// 先上报，成功后再结束交易。
///
/// 上报失败时**不**结束交易，错误原样上抛。
///
/// 上报回调拿到的是**交易 JWS 的副本**而不是借用：回调返回的 Future 会跨越
/// `await` 点，借用参数会让 Future 带上短生命周期，上层无法构造。
pub async fn report_then_finish<T, F, Fut, R>(transaction: &T, report: F) -> Result<R, PayError>
where
    T: PendingTransaction + ?Sized,
    F: FnOnce(String) -> Fut,
    Fut: Future<Output = Result<R, PayError>>,
{
    let transaction_id = transaction.transaction_id().to_owned();
    let result = report(transaction.jws().to_owned()).await.map_err(|error| {
        // 上报失败与 finish 失败的后果完全不同：前者是「没记上账」，
        // 后者是「记上了但 StoreKit 还会再投」。日志要能区分，否则无从定位重投来源。
        eprintln!(
            "[taim-pay] Apple 交易上报失败，本次不结束交易，StoreKit 会重新投递: transaction_id={transaction_id} error={error}"
        );
        error
    })?;
    transaction.finish().await.map_err(|error| {
        // 结束失败不是上报失败：账已经记上了，缺的是「告诉 StoreKit 这笔已处理」。
        // 归到同一个变体里，上层就会把它当成「上报没成功」而漏掉余额刷新。
        eprintln!(
            "[taim-pay] Apple 交易上报成功但结束交易失败，StoreKit 可能继续投递同一笔交易: transaction_id={transaction_id} error={error}"
        );
        PayError::FinishFailed(error.to_string())
    })?;
    eprintln!("[taim-pay] Apple 交易上报成功且已结束交易: transaction_id={transaction_id}");
    Ok(result)
}

/// `POST /app-api/pay/apple/sync` 的请求体。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppleSyncRequest {
    /// Apple 签名的交易 JWS。
    pub transaction_jws: String,
}

/// `POST /app-api/pay/apple/sync` 的响应体。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppleSyncResult {
    /// 本次上报的交易 ID。
    #[serde(default)]
    pub transaction_id: String,
    /// 本次上报是否新建了订单。
    #[serde(default)]
    pub order_created: bool,
    /// 本次上报回填了挂起通知的数量。
    #[serde(default)]
    pub backfilled_notification_count: i32,
    /// 本次上报补发的余额批次数。
    #[serde(default)]
    pub granted_count: i32,
}

/// 上报一笔 Apple 交易。
///
/// 幂等由后端保证：同一笔交易重复上报不会重复发放余额。
///
/// `transaction_jws` 按值传入：返回的 Future 会跨越 await 点，
/// 借用入参会让 Future 带上入参的生命周期，上层闭包无法构造。
pub async fn report_apple_transaction(
    client: &ApiClient,
    config: &PayConfig,
    transaction_jws: String,
) -> Result<AppleSyncResult, PayError> {
    let url = config.apple_sync_url();
    let request = AppleSyncRequest {
        transaction_jws,
    };
    client
        .post_json_with_decode::<AppleSyncResult>(&url, &request, "report_apple_transaction")
        .await
        .map_err(|e| {
            // 会话失效必须原样透出：上报带着旧认证头持续 401 时，
            // 工作区据此走统一清理与登录引导，而不是静默重试。
            if matches!(e, ApiError::SessionExpired { .. }) {
                PayError::SessionExpired
            } else {
                PayError::ReportFailed(e.to_string())
            }
        })
}

/// 取购买所需的 `appAccountToken`。
///
/// 拿不到就中止购买：没有身份标识的交易无法定位会员，
/// 余额只能等用户主动上报时才补发。
pub async fn fetch_app_account_token(
    client: &ApiClient,
    config: &PayConfig,
) -> Result<String, PayError> {
    let url = config.apple_app_account_token_url();
    let token = client
        .get_json_with_decode::<String>(&url, None, "fetch_app_account_token")
        .await
        .map_err(|e| {
            // 会话失效必须原样透出：没有会员身份就不能产出归属交易，
            // 调用方据此走统一清理与登录引导，而不是报「拿不到 token」。
            if matches!(e, ApiError::SessionExpired { .. }) {
                PayError::SessionExpired
            } else {
                PayError::ReportFailed(e.to_string())
            }
        })?;
    if token.trim().is_empty() {
        return Err(PayError::NotSignedIn);
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    /// 记录 `finish` 是否被调用的假交易。
    struct FakeTransaction {
        jws: String,
        finished: AtomicBool,
        /// `finish` 要返回的错误文本；`None` 表示成功。
        finish_error: Mutex<Option<String>>,
    }

    impl FakeTransaction {
        fn new(jws: &str) -> Self {
            Self {
                jws: jws.to_owned(),
                finished: AtomicBool::new(false),
                finish_error: Mutex::new(None),
            }
        }
    }

    #[async_trait::async_trait]
    impl PendingTransaction for FakeTransaction {
        fn jws(&self) -> &str {
            &self.jws
        }

        fn transaction_id(&self) -> &str {
            &self.jws
        }

        async fn finish(&self) -> Result<(), PayError> {
            self.finished.store(true, Ordering::SeqCst);
            let error = self
                .finish_error
                .lock()
                .map_err(|_| PayError::Platform("finish mutex poisoned".to_owned()))?;
            match error.as_deref() {
                Some(message) => Err(PayError::Platform(message.to_owned())),
                None => Ok(()),
            }
        }
    }

    #[tokio::test]
    async fn finish_is_called_after_successful_report() {
        let transaction = FakeTransaction::new("jws-1");
        let reported = Mutex::new(String::new());
        let reporter = &reported;

        report_then_finish(&transaction, |jws| async move {
            *reporter.lock().unwrap() = jws;
            Ok(())
        })
        .await
        .unwrap();

        assert_eq!(reported.lock().unwrap().as_str(), "jws-1");
        assert!(
            transaction.finished.load(Ordering::SeqCst),
            "上报成功后必须结束交易"
        );
    }

    #[tokio::test]
    async fn finish_is_not_called_when_report_fails() {
        // 这是本 crate 最重要的一条契约：上报失败时不结束交易，
        // StoreKit 才会在下次 `Transaction.updates` 里重新投递这笔交易。
        let transaction = FakeTransaction::new("jws-2");

        let result = report_then_finish(&transaction, |_jws| async {
            Err::<(), _>(PayError::ReportFailed("backend down".to_owned()))
        })
        .await;

        assert!(result.is_err(), "上报失败必须上抛错误");
        assert!(
            !transaction.finished.load(Ordering::SeqCst),
            "上报失败时不能结束交易，否则这笔交易再也不会被重新投递"
        );
    }

    #[tokio::test]
    async fn finish_failure_is_reported_as_finish_failed_not_report_failed() {
        // 结束失败与上报失败的后果相反：账已经记上了，余额该变；
        // 把它归到上报失败会让上层漏掉余额刷新。
        let transaction = FakeTransaction::new("jws-finish");
        *transaction.finish_error.lock().unwrap() = Some("storekit refused".to_owned());

        let result = report_then_finish(&transaction, |_jws| async { Ok(()) }).await;

        match result {
            Err(PayError::FinishFailed(message)) => {
                assert!(
                    message.contains("storekit refused"),
                    "结束失败的原始原因必须保留，否则无法定位: {message}"
                );
            }
            Err(other) => panic!("结束失败必须归到 FinishFailed，实际是 {other:?}"),
            Ok(_) => panic!("结束失败必须上抛错误"),
        }
    }

    #[tokio::test]
    async fn report_receives_the_transaction_jws() {
        let transaction = FakeTransaction::new("jws-3");
        let seen = Mutex::new(None);
        let reporter = &seen;

        report_then_finish(&transaction, |jws| async move {
            *reporter.lock().unwrap() = Some(jws);
            Ok(())
        })
        .await
        .unwrap();

        assert_eq!(seen.lock().unwrap().as_deref(), Some("jws-3"));
    }

    #[tokio::test]
    async fn finish_failure_is_propagated() {
        let transaction = FakeTransaction::new("jws-4");
        *transaction.finish_error.lock().unwrap() = Some("finish failed".to_owned());

        let result = report_then_finish(&transaction, |_jws| async { Ok(()) }).await;

        assert!(result.is_err(), "结束交易失败必须上抛，不能当作已上报");
    }

    #[tokio::test]
    async fn report_result_is_returned_after_finish() {
        // 上报成功后的返回值要透传给调用方：交易 ID 是上层刷新余额的凭据。
        let transaction = FakeTransaction::new("jws-5");

        let result = report_then_finish(&transaction, |_jws| async { Ok("tx-42") })
            .await
            .unwrap();

        assert_eq!(result, "tx-42");
    }

    #[test]
    fn apple_sync_request_uses_camel_case_key() {
        let request = AppleSyncRequest {
            transaction_jws: "jws".to_owned(),
        };
        let rendered = serde_json::to_value(&request).unwrap();
        assert_eq!(rendered["transactionJws"], "jws");
    }

    #[test]
    fn apple_sync_result_reads_camel_case_keys() {
        let parsed: AppleSyncResult = serde_json::from_value(serde_json::json!({
            "transactionId": "2000000847061555",
            "orderCreated": true,
            "backfilledNotificationCount": 1,
            "grantedCount": 2
        }))
        .unwrap();
        assert_eq!(parsed.transaction_id, "2000000847061555");
        assert!(parsed.order_created);
        assert_eq!(parsed.backfilled_notification_count, 1);
        assert_eq!(parsed.granted_count, 2);
    }
}
