//! StoreKit 2 的原生调用封装。
//!
//! 本模块只在「macOS + `app-store-distribution`」形态下编译：
//! StoreKit 2 的购买面板依赖 App Store Connect 上架的内购商品，
//! 非 App Store 分发形态没有这个前提。
//!
//! ## 调用线程
//!
//! `AsyncPurchase::buy` 与 `AsyncProducts::fetch` 的 Future 是 `Send` 的，
//! 但它们要等 **主线程的 run loop** 来跑主 actor 上的任务。
//! 因此它们必须在**工作线程**上被驱动：GPUI 主线程 `await` 会让主 actor 无从运行，
//! 购买面板永远弹不出来。调用方（应用层）用 `process_runtime::spawn` 起任务即可。
//!
//! `Transaction::finish()` 与 `TransactionStream::next()` 是阻塞式 FFI
//! （底层 `NSCondition` 队列），同样不能放在 GUI 主线程上：
//! `finish()` 在主线程调用会直接返回 `NotSupported`（主 actor 无法在等待期间运行）。
//! 前者挪到 `spawn_blocking`，后者由专用线程独占推进。

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use storekit::async_api::{AsyncPurchase, AsyncProducts};
use storekit::{PurchaseOption, PurchaseResult, Product, Transaction, VerificationResult};

use crate::catalog::BillingPeriod;
use crate::error::PayError;
use crate::report::PendingTransaction;

/// 一次 StoreKit 商品查询的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreKitProduct {
    /// StoreKit 商品 ID，与后端 `ai_product_offering.channel_product_id` 对齐。
    pub id: String,
    /// StoreKit 给出的本地化展示名。
    pub display_name: String,
    /// StoreKit 给出的本地化价格：用户所在地区、货币的真实定价。
    pub display_price: String,
    /// StoreKit 给出的数值价格：同一笔钱的数值形式。
    ///
    /// 只用于比较档位之间的相对关系（如年付折扣），不用于展示。
    pub numeric_price: String,
    /// 定价币种（ISO 4217）。
    pub currency_code: String,
    /// 自动续期商品的计费周期；一次性商品没有周期。
    pub billing_period: Option<BillingPeriod>,
}

/// StoreKit 的一次购买结果。
#[derive(Debug)]
pub enum StoreKitPurchase {
    /// 购买成功，带一笔待上报的交易。
    Paid(StoreKitTransaction),
    /// 用户主动取消。
    Cancelled,
    /// 等待平台批准（Ask to Buy、家长控制）。
    Pending,
}

/// 一笔待上报的 StoreKit 交易。
///
/// 持有交易句柄是必须的：`finish()` 要在 StoreKit 侧结束这笔交易，
/// 只有交易对象本身能做这件事，JWS 字符串不能。
#[derive(Clone, Debug)]
pub struct StoreKitTransaction {
    jws: String,
    /// StoreKit 的交易 ID，后端按它做幂等键。
    transaction_id: String,
    transaction: Transaction,
    /// StoreKit 的验签结论。
    ///
    /// 客户端的验签结论**不是**权威结论（权威判定在后端），
    /// 因此验签失败不阻断上报：后端会自己验签并给出最终判定。
    /// 这个标记只用于日志与诊断。
    verified: bool,
}

impl StoreKitTransaction {
    /// 从 StoreKit 的验签结果构造。
    pub fn from_verification(verification: VerificationResult<Transaction>) -> Self {
        let verified = verification.is_verified();
        let (transaction, metadata, _failure) = verification.into_parts();
        Self {
            jws: metadata.jws_representation().to_owned(),
            transaction_id: transaction.data().id.to_string(),
            transaction,
            verified,
        }
    }

    /// StoreKit 的验签是否通过。
    pub fn is_verified(&self) -> bool {
        self.verified
    }

    /// StoreKit 的交易 ID。
    pub fn transaction_id(&self) -> &str {
        &self.transaction_id
    }
}

#[async_trait::async_trait]
impl PendingTransaction for StoreKitTransaction {
    fn jws(&self) -> &str {
        &self.jws
    }

    fn transaction_id(&self) -> &str {
        &self.transaction_id
    }

    async fn finish(&self) -> Result<(), PayError> {
        // `finish()` 走 StoreKit 的主 actor，是阻塞式调用：
        // 在 GUI 主线程上调用会拿到 `NotSupported`（主 actor 无法在等待期间运行），
        // 因此挪到阻塞线程池执行。
        let transaction = self.transaction.clone();
        let transaction_id = self.transaction_id.clone();
        let verified = self.verified;
        eprintln!("[taim-pay] 开始结束 Apple 交易: transaction_id={transaction_id} verified={verified}");
        let outcome = tokio::task::spawn_blocking(move || transaction.finish())
            .await
            .map_err(|e| PayError::Platform(format!("finish task failed: {e}")))?;
        match outcome {
            Ok(()) => {
                eprintln!("[taim-pay] Apple 交易已结束: transaction_id={transaction_id}");
                Ok(())
            }
            Err(error) => {
                let error = map_storekit_error(error);
                // 结束失败的后果是 StoreKit 继续投递同一笔交易：
                // 交易编号必须落在日志里，否则无法把它和服务端收到的重复上报对上。
                eprintln!(
                    "[taim-pay] 结束 Apple 交易失败，StoreKit 可能继续投递同一笔交易: transaction_id={transaction_id} verified={verified} error={error}"
                );
                Err(error)
            }
        }
    }
}

/// 查询 StoreKit 商品，取回本地化展示价。
///
/// 后端目录给出的 `price` 只是参考值，展示一律用 StoreKit 的 `displayPrice`。
pub async fn fetch_products(identifiers: &[String]) -> Result<Vec<StoreKitProduct>, PayError> {
    if identifiers.is_empty() {
        // 空 ID 列表要单独打一条：它会跳过整个 StoreKit 查询，
        // 没有这条日志时「后端没给渠道报价」与「StoreKit 查不到」长得一样。
        eprintln!("[taim-pay] StoreKit 查询商品: identifiers 为空，跳过查询");
        return Ok(Vec::new());
    }
    eprintln!("[taim-pay] StoreKit 查询商品: identifiers={identifiers:?}");
    let future = AsyncProducts::fetch(identifiers).map_err(map_storekit_error)?;
    let products = future.await.map_err(map_storekit_error)?;
    // StoreKit 查不到商品时不报错，只是把商品从结果里去掉：
    // 调用方拿到的是「少几个商品」而不是失败，因此必须在这里把原始返回打全，
    // 否则「商品 ID 没配对」与「商品确实不存在」在日志里长得一模一样。
    eprintln!("[taim-pay] StoreKit 返回商品数: {}/{}", products.len(), identifiers.len());
    for product in &products {
        eprintln!(
            "[taim-pay] StoreKit 商品: id={} display_name={} display_price={} numeric_price={} currency={} billing_period={:?}",
            product.id,
            product.display_name,
            product.display_price,
            product.price,
            product.currency_code.as_deref().unwrap_or_default(),
            product.subscription.as_ref().map(|subscription| {
                (
                    subscription.subscription_period.unit.as_str().to_owned(),
                    subscription.subscription_period.value,
                )
            }),
        );
    }
    // 请求了但没回来的 ID：这是「商品 ID 与 App Store Connect 不匹配」的直接证据。
    for identifier in identifiers {
        if !products.iter().any(|product| product.id == *identifier) {
            eprintln!("[taim-pay] StoreKit 未返回该商品 ID: {identifier}");
        }
    }
    Ok(products.into_iter().map(StoreKitProduct::from).collect())
}

/// 发起一次购买。
///
/// `app_account_token` 是购买身份标识：没有它，后端只能靠 App 主动上报回填会员归属，
/// 余额发放会被推迟到用户下一次主动操作。
pub async fn buy(
    product_id: &str,
    app_account_token: &str,
) -> Result<StoreKitPurchase, PayError> {
    let options = [PurchaseOption::AppAccountToken {
        app_account_token: app_account_token.to_owned(),
    }];
    let future = AsyncPurchase::buy(product_id, &options).map_err(map_storekit_error)?;
    let outcome = future.await.map_err(map_storekit_error)?;
    Ok(map_purchase_outcome(outcome))
}

/// 发起一次购买，并把购买面板锚定到指定窗口。
///
/// `window_ptr` 是 `NSWindow *` 的原始地址（`0` 表示没有可用窗口）。
/// 不传窗口时，macOS 会把面板挂到 `NSApp.keyWindow`：
/// 那个窗口由系统挑选，可能不是用户正在看的那个，
/// 面板会被摆到屏幕边缘，确认按钮因此被裁掉。
/// 锚定到真实窗口后面板位置由 AppKit 计算，按钮不会缺失。
///
/// 锚定能力要求 macOS 15.2+（`Product.purchase(confirmIn:)`）。
/// 低版本会返回 `NotSupported`，此时回退到不锚定的 [`buy`]：
/// 旧系统上少一个确定性问题，不能因此让购买直接不可用。
pub async fn buy_in_window(
    product_id: &str,
    app_account_token: &str,
    window_ptr: usize,
) -> Result<StoreKitPurchase, PayError> {
    if window_ptr == 0 {
        // 拿不到窗口就退到不锚定路径：macOS 会把面板挂到系统自己挑的窗口，
        // 面板常被摆到屏幕边缘，确认按钮因此被裁掉，用户看不到「购买」入口。
        // 这里打日志是为了区分「锚定失败」与「锚定成功但 Apple 仍渲染错」。
        eprintln!(
            "[taim-pay] 购买面板未锚定: window_ptr=0，改用不锚定购买路径 product_id={product_id}"
        );
        return buy(product_id, app_account_token).await;
    }
    let options = [PurchaseOption::AppAccountToken {
        app_account_token: app_account_token.to_owned(),
    }];
    let future = match start_anchored_purchase(product_id, &options, window_ptr) {
        Ok(future) => future,
        // 锚定这条路走不通：退回到不锚定的购买，面板位置不如锚定好，
        // 但比完全买不了强。真正的失败原因由后续那次购买给出。
        Err(error) => {
            eprintln!(
                "[taim-pay] 购买面板锚定发起失败，改用不锚定购买路径: product_id={product_id} error={error}"
            );
            return buy(product_id, app_account_token).await;
        }
    };
    let outcome = match future.await {
        Ok(outcome) => {
            // 面板已按窗口锚定弹出：此时若确认按钮仍缺失，
            // 责任在 Apple 侧的渲染（已知 Apple Bug FB24205748），
            // 不在本应用的锚定逻辑。
            eprintln!(
                "[taim-pay] 购买面板已锚定到窗口弹出: product_id={product_id} window_ptr=0x{window_ptr:x}"
            );
            outcome
        }
        Err(error) => {
            let error = map_storekit_error(error);
            // 锚定不受支持时退回不锚定的购买：面板位置不如锚定好，
            // 但比完全买不了强。
            if matches!(error, PayError::StoreUnavailable(_)) {
                eprintln!(
                    "[taim-pay] StoreKit 不支持窗口锚定购买，回退到不锚定路径: {error}"
                );
                return buy(product_id, app_account_token).await;
            }
            eprintln!("[taim-pay] 窗口锚定购买失败: product_id={product_id} error={error}");
            return Err(error);
        }
    };
    Ok(map_purchase_outcome(outcome))
}

/// 发起一次锚定到窗口的购买，返回等待结果的 future。
///
/// 窗口句柄在这里构造并立即释放：`NSWindowHandle` 内含 `NonNull`，
/// 不是 `Send`，把它留在 async 状态机里会让整个 future 失去 `Send`，
/// 也就无法放到工作线程上驱动。而 `buy_in_window` 只在调用瞬间读取指针，
/// Swift 侧随后自行持有窗口，因此句柄不必活过这次调用。
///
/// Swift 侧的窗口存活由它自己保证：`skRunMainActorAsync` 的闭包强引用捕获
/// 窗口对象，捕获发生在本次 FFI 调用返回之前，之后窗口才被派发到主 actor。
fn start_anchored_purchase(
    product_id: &str,
    options: &[PurchaseOption],
    window_ptr: usize,
) -> Result<storekit::async_api::PurchaseFuture, PayError> {
    // SAFETY: 指针由调用方保证在本次调用期间指向存活的 `NSWindow`。
    // `NSWindowHandle` 不持有所有权，StoreKit 侧只在调用期间借用它。
    let handle = unsafe { storekit::NSWindowHandle::from_raw(window_ptr as *mut c_void) }
        .ok_or_else(|| PayError::StoreUnavailable("native window pointer is null".to_owned()))?;
    AsyncPurchase::buy_in_window(product_id, &handle, options).map_err(map_storekit_error)
}

/// 把 StoreKit 的购买结果映射成本 crate 的结论。
///
/// 两条购买路径（锚定窗口 / 不锚定）共用它：
/// 两者的差别只在面板挂在哪儿，成交语义完全一样。
fn map_purchase_outcome(outcome: PurchaseResult) -> StoreKitPurchase {
    match outcome {
        PurchaseResult::Success(verification) => {
            let transaction = StoreKitTransaction::from_verification(verification);
            eprintln!(
                "[taim-pay] Apple 购买成功，等待上报: transaction_id={} verified={}",
                transaction.transaction_id(),
                transaction.is_verified()
            );
            StoreKitPurchase::Paid(transaction)
        }
        PurchaseResult::UserCancelled => StoreKitPurchase::Cancelled,
        PurchaseResult::Pending => StoreKitPurchase::Pending,
    }
}

/// 收集当前权益里的全部交易（恢复购买用）。
///
/// 权益流是**有限**的：它把当前已购买且未过期的交易发完就结束。
/// 整轮收集在阻塞线程里完成：推进交易流是阻塞式 FFI，不能占着异步执行器。
pub async fn collect_current_entitlements() -> Result<Vec<StoreKitTransaction>, PayError> {
    tokio::task::spawn_blocking(|| {
        let mut stream = Transaction::current_entitlements().map_err(map_storekit_error)?;
        let mut transactions = Vec::new();
        loop {
            match stream.next() {
                Ok(Some(verification)) => {
                    let transaction = StoreKitTransaction::from_verification(verification);
                    // 恢复购买会把当前权益里的每笔交易都上报一遍，
                    // 其中包含监听器已经上报过的：日志要能区分这两条路径。
                    eprintln!(
                        "[taim-pay] 恢复购买收集到一笔交易: transaction_id={} verified={}",
                        transaction.transaction_id(),
                        transaction.is_verified()
                    );
                    transactions.push(transaction);
                }
                Ok(None) => break,
                // 单笔交易出错不能终止整轮收集：其余交易仍然可以恢复。
                Err(storekit::StoreKitError::Verification(_)) => continue,
                Err(error) => return Err(map_storekit_error(error)),
            }
        }
        eprintln!("[taim-pay] 恢复购买收集完成: count={}", transactions.len());
        Ok(transactions)
    })
    .await
    .map_err(|e| PayError::Platform(format!("entitlement collection task failed: {e}")))?
}

/// 交易流推进出的一条事件。
#[derive(Debug)]
pub enum StreamEvent {
    /// 一笔新交易。
    Transaction(StoreKitTransaction),
    /// 流本身出错：监听结束。
    Failed(PayError),
    /// 流正常结束。
    Finished,
}

/// 交易监听的句柄。
///
/// 监听器是一个**进程期长生命周期任务**：
/// - 所有者：应用层持有本句柄；
/// - 取消路径：句柄被 drop 时置位取消标记，专用线程在下一轮轮询时退出；
/// - 清理时机：每笔交易上报成功后即 `finish()`，StoreKit 不会重复投递。
pub struct TransactionListener {
    receiver: tokio::sync::mpsc::UnboundedReceiver<StreamEvent>,
    /// 置位后线程退出。
    cancel: Arc<AtomicBool>,
    /// 独占交易流的线程。
    ///
    /// `storekit::TransactionStream` 内部是裸指针，不是 `Send`，
    /// 只能在创建它的线程上推进：因此流在**线程内部**创建，
    /// 不跨线程搬运。
    _thread: std::thread::JoinHandle<()>,
}

impl TransactionListener {
    /// 等待下一笔交易。
    ///
    /// 返回 `None` 表示监听已结束（流关闭、出错或应用层取消）。
    pub async fn next(&mut self) -> Option<StoreKitTransaction> {
        loop {
            match self.receiver.recv().await {
                Some(StreamEvent::Transaction(transaction)) => return Some(transaction),
                Some(StreamEvent::Failed(_)) | Some(StreamEvent::Finished) | None => return None,
            }
        }
    }
}

impl Drop for TransactionListener {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

/// 启动交易监听。
///
/// 监听的是 `Transaction.updates`：它覆盖「App 运行期间的任何交易状态变化」，
/// 包括**另一台设备上的购买**——这是客户端唯一能把跨设备购买闭环的路径。
///
/// 流在专用线程内创建并推进：`TransactionStream` 不是 `Send`，
/// 且推进它是阻塞式 FFI，不能占用异步执行器或 GUI 主线程。
pub fn spawn_update_listener() -> TransactionListener {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let thread_cancel = Arc::clone(&cancel);
    // 线程内用一份克隆：外层要保留原始 sender，
    // 以便线程起不来时把失败交给上层而不是返回一个永远等不到事件的句柄。
    let thread_sender = sender.clone();
    let thread = std::thread::Builder::new()
        .name("taim-storekit-updates".to_owned())
        .spawn(move || {
            let mut stream = match Transaction::updates() {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = thread_sender.send(StreamEvent::Failed(map_storekit_error(error)));
                    return;
                }
            };
            loop {
                if thread_cancel.load(Ordering::SeqCst) {
                    break;
                }
                match stream.next_timeout(STREAM_POLL_INTERVAL) {
                    Ok(Some(verification)) => {
                        let transaction = StoreKitTransaction::from_verification(verification);
                        // 投递即记录：StoreKit 的重投表现为同一笔交易反复出现在这里，
                        // 交易编号是唯一能把它与「恢复购买」那条路径区分开的标识。
                        eprintln!(
                            "[taim-pay] StoreKit 投递了一笔交易: transaction_id={} verified={}",
                            transaction.transaction_id(),
                            transaction.is_verified()
                        );
                        if thread_sender.send(StreamEvent::Transaction(transaction)).is_err() {
                            break;
                        }
                    }
                    Ok(None) => {
                        let _ = thread_sender.send(StreamEvent::Finished);
                        break;
                    }
                    // 超时表示这段时间没有新交易，继续等。
                    Err(storekit::StoreKitError::TimedOut(_)) => continue,
                    Err(error) => {
                        let _ = thread_sender.send(StreamEvent::Failed(map_storekit_error(error)));
                        break;
                    }
                }
            }
        });
    match thread {
        Ok(thread) => TransactionListener {
            receiver,
            cancel,
            _thread: thread,
        },
        Err(error) => {
            let _ = sender.send(StreamEvent::Failed(PayError::Platform(format!(
                "cannot spawn StoreKit listener: {error}"
            ))));
            TransactionListener {
                receiver,
                cancel,
                _thread: std::thread::spawn(|| {}),
            }
        }
    }
}

/// 交易流的轮询间隔。
///
/// 用带超时的推进而不是无超时阻塞：监听器要能在调用方取消后及时退出，
/// 而无超时的 `next()` 会一直挂在 StoreKit 的条件变量上。
pub const STREAM_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// 把 `StoreKitError` 映射到 `PayError`。
///
/// 映射依据见 `taim-doc/ai支持苹果订阅/Rust端接入Apple内购与余额.md` §5.7：
/// 只有「商品本身不存在」与「StoreKit 不可用」需要区分对待，
/// 其余一律归入平台错误——错误文本是英文平台原文，不外透给用户。
pub fn map_storekit_error(error: storekit::StoreKitError) -> PayError {
    match error {
        storekit::StoreKitError::InvalidArgument(message) => PayError::ProductUnavailable(message),
        storekit::StoreKitError::NotSupported(message) => PayError::StoreUnavailable(message),
        storekit::StoreKitError::TimedOut(message) => PayError::Platform(message),
        storekit::StoreKitError::Framework(error) => PayError::Platform(format!(
            "{} (domain={}, code={})",
            error.localized_description, error.domain, error.code
        )),
        storekit::StoreKitError::Verification(failure) => {
            PayError::Platform(failure.localized_description)
        }
        storekit::StoreKitError::Unknown(message) => PayError::Platform(message),
    }
}

/// 便捷转换：`Product` → [`StoreKitProduct`]。
impl From<Product> for StoreKitProduct {
    fn from(product: Product) -> Self {
        let billing_period = product.subscription.as_ref().and_then(|subscription| {
            let period = &subscription.subscription_period;
            if BillingPeriod::is_monthly(period.unit.as_str(), period.value) {
                Some(BillingPeriod::Monthly)
            } else if BillingPeriod::is_annual(period.unit.as_str(), period.value) {
                Some(BillingPeriod::Annual)
            } else {
                None
            }
        });
        Self {
            id: product.id,
            display_name: product.display_name,
            display_price: product.display_price,
            numeric_price: product.price,
            currency_code: product.currency_code.unwrap_or_default(),
            billing_period,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_argument_maps_to_product_unavailable() {
        // 商品 ID 在 StoreKit 侧不存在：这是配置问题，要与「StoreKit 不可用」区分。
        let error = map_storekit_error(storekit::StoreKitError::InvalidArgument(
            "unknown product id".to_owned(),
        ));
        assert!(matches!(error, PayError::ProductUnavailable(_)));
    }

    #[test]
    fn not_supported_maps_to_store_unavailable() {
        let error = map_storekit_error(storekit::StoreKitError::NotSupported(
            "presents StoreKit UI on the main actor".to_owned(),
        ));
        assert!(matches!(error, PayError::StoreUnavailable(_)));
    }

    #[test]
    fn timeout_and_unknown_map_to_platform_error() {
        assert!(matches!(
            map_storekit_error(storekit::StoreKitError::TimedOut("t".to_owned())),
            PayError::Platform(_)
        ));
        assert!(matches!(
            map_storekit_error(storekit::StoreKitError::Unknown("u".to_owned())),
            PayError::Platform(_)
        ));
    }
}
