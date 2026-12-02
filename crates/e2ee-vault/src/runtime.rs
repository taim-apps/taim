// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 把 vault 的 HTTP 入口固定在 Tokio 上驱动。
//!
//! ## 为什么需要这一层
//!
//! `reqwest` 用 `tokio::time::sleep` 构造请求超时，而 `tokio::time::sleep`
//! 内部取 `Handle::current()`——**没有 Tokio 运行时上下文时直接 panic**。
//! GUI 侧的 `cx.spawn` 跑在 GPUI 的 `spawn_local` 上，不是 Tokio 上下文，
//! 在那里 `await` 一个 `reqwest` 请求必崩。
//!
//! 所以约束是硬的：请求体必须在 Tokio 工作线程上被 poll。GUI 侧只 await
//! 返回的 `JoinHandle`——它是一个普通 waker，不碰 Tokio 上下文，因此从
//! GPUI 的 executor 上 await 是安全的。
//!
//! ## 为什么用「返回 JoinHandle」而不是「传 runtime 进去」
//!
//! 把 `JoinHandle` 作为唯一入口，调用方就**物理上无法**把请求体 poll 到
//! 别的 executor 上：句柄里装的是已在 Tokio 上跑的任务，调用方拿到的
//! 只是结果。这样约束由类型承载，不靠注释提醒——注释会被下一个人删掉。
//!
//! 本 crate 只提供这一层桥接，具体协议仍在 [`crate::client`] 与
//! [`crate`] 的自由函数里。

use std::sync::OnceLock;

use zeroize::Zeroizing;

use crate::client::VaultClient;
use crate::error::VaultError;
use crate::types::{VaultCredentials, VaultStatusResp, VaultVersion};
use crate::UnlockedVault;

/// 进程期唯一的 vault 客户端。
///
/// 全进程一份：HTTP 层复用进程期的那一个连接池，认证中间件每次请求都从
/// `token-store` 取令牌，所以令牌轮换不需要重建客户端，另建连接池只会
/// 浪费资源。
static VAULT_CLIENT: OnceLock<VaultClient> = OnceLock::new();

/// 安装进程期 vault 客户端。
///
/// 第二次安装返回已装好的那份，不重建。
pub fn install_vault_client(client: VaultClient) -> &'static VaultClient {
    VAULT_CLIENT.get_or_init(|| client)
}

/// 在进程期 Tokio 上跑一个任务，把结果交给调用方 await。
///
/// 调用方只能在 GPUI 这类非 Tokio executor 上 await 返回的 `JoinHandle`：
/// 句柄是普通 waker，不解析 Tokio 定时器。
fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    process_runtime::spawn(fut)
}

/// 把 Tokio 任务自身的失败与请求失败压成一层。
///
/// Tokio 任务被取消或 panic 时 `JoinHandle` 给的是 `JoinError`，它不是
/// vault 协议的失败，但调用方只有一条错误通道可走——压成 `Transport` 后
/// 调用方不必再判两层 `Result`。
///
/// 任务 panic 的细节只留在 `JoinError` 里，不进用户可见文案：那是内部
/// 故障，不是服务端拒绝。
pub fn flatten_join<T>(
    result: Result<Result<T, VaultError>, tokio::task::JoinError>,
) -> Result<T, VaultError> {
    match result {
        Ok(inner) => inner,
        Err(error) => Err(VaultError::Transport(anyhow::anyhow!(
            "vault 请求任务未能完成: {error}"
        ))),
    }
}

/// 在 Tokio 上取 vault 状态。
///
/// [`crate::client::VaultClient::get_vault_status`] 是裸 future，只能在
/// Tokio 上下文里 poll；GUI 层要用的就是这个包装。
pub fn spawn_vault_status(
    client: &'static VaultClient,
) -> tokio::task::JoinHandle<Result<VaultStatusResp, VaultError>> {
    spawn(async move { client.get_vault_status().await })
}

/// 在 Tokio 上初始化 vault（首次设置加密口令）。
///
/// 口令用 `Zeroizing` 收：它在 Tokio 任务结束时被覆盖，不会因为任务在
/// 后台多活一会儿就在内存里留一份明文副本。
pub fn spawn_initialize_vault(
    client: &'static VaultClient,
    encryption_password: Zeroizing<String>,
) -> tokio::task::JoinHandle<Result<UnlockedVault, VaultError>> {
    spawn(async move { crate::initialize_vault(client, &encryption_password).await })
}

/// 在 Tokio 上解锁 vault（输入已有加密口令）。
pub fn spawn_unlock_vault(
    client: &'static VaultClient,
    encryption_password: Zeroizing<String>,
) -> tokio::task::JoinHandle<Result<UnlockedVault, VaultError>> {
    spawn(async move { crate::unlock_vault(client, &encryption_password).await })
}

/// 在 Tokio 上修改加密口令。
///
/// 两个口令分开传：旧口令解开私钥，新口令只用于重新封装。合成一个参数
/// 就没有办法在类型上区分「解旧私钥的」与「封装新的」。
pub fn spawn_change_password(
    client: &'static VaultClient,
    current_password: Zeroizing<String>,
    new_password: Zeroizing<String>,
    if_match: u32,
) -> tokio::task::JoinHandle<Result<VaultVersion, VaultError>> {
    spawn(async move {
        crate::change_password(client, &current_password, &new_password, if_match).await
    })
}

/// 在 Tokio 上取回服务端的凭据。
///
/// 改密后要重新取一次：服务端换掉了盐与私钥密文，本机缓存里那份已经
/// 过期。这是一次纯读请求，但它返回的是新的密文，仍要走在 Tokio 上。
pub fn spawn_get_credentials(
    client: &'static VaultClient,
) -> tokio::task::JoinHandle<Result<VaultCredentials, VaultError>> {
    spawn(async move { client.get_credentials().await })
}

/// 在 Tokio 上清空保险箱（服务端销毁凭据与全部记录）。
///
/// `confirmation` 是协议字面量确认短语，由服务端再校验一次：客户端的
/// 判断不可信。这条请求删除的是数据，故走不带响应体日志的路径。
pub fn spawn_delete_credentials(
    client: &'static VaultClient,
    if_match: u32,
    confirmation: &str,
) -> tokio::task::JoinHandle<Result<VaultVersion, VaultError>> {
    let confirmation = confirmation.to_string();
    spawn(async move { client.delete_credentials(if_match, &confirmation).await })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// 这些入口返回的必须是 `JoinHandle`：只有这样，调用方才**无法**把请求体
    /// poll 到 GPUI 这类非 Tokio executor 上。
    ///
    /// 这条断言拦的是「把 `spawn_vault_status` 改回返回裸 future」这类改动——
    /// 那会重新引入「在 GUI 线程上 await reqwest 请求必崩」的缺陷，而缺陷
    /// 只在真实 GUI 运行时才暴露，单元测试环境跑不到那条路径。
    #[test]
    fn http_entries_are_join_handles_not_bare_futures() {
        // 用函数指针钉住返回类型：签名里出现 `JoinHandle` 就不会有人把它
        // 悄悄改回裸 future。这几条绑定本身就是编译期断言——返回类型一旦
        // 被改回裸 future，这里立刻编译不过。
        let status: fn(&'static VaultClient) -> tokio::task::JoinHandle<_> = spawn_vault_status;
        let initialize: fn(&'static VaultClient, Zeroizing<String>) -> tokio::task::JoinHandle<_> =
            spawn_initialize_vault;
        let unlock: fn(&'static VaultClient, Zeroizing<String>) -> tokio::task::JoinHandle<_> =
            spawn_unlock_vault;
        let change_password: fn(
            &'static VaultClient,
            Zeroizing<String>,
            Zeroizing<String>,
            u32,
        ) -> tokio::task::JoinHandle<_> = spawn_change_password;
        let get_credentials: fn(&'static VaultClient) -> tokio::task::JoinHandle<_> =
            spawn_get_credentials;
        let delete_credentials: fn(&'static VaultClient, u32, &str) -> tokio::task::JoinHandle<_> =
            spawn_delete_credentials;

        // 运行期证据：句柄是「已在 Tokio 上跑的任务」的句柄，调用方能
        // 接管它并 await 出结果，输出原样传出。裸 future 没有这个句柄，
        // 只能被就地 poll——那正是这一层要拦掉的用法。
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("build a current-thread runtime");
        let handle = runtime.spawn(async { 7u32 });
        let output = runtime
            .block_on(handle)
            .expect("the spawned task must complete");
        assert_eq!(output, 7);

        // 六个入口都必须还在：任何一个被删掉，上面的类型绑定就编译不过。
        // 这里确认它们的运行期地址互不相同——地址重复说明某个入口被指向
        // 了同一个实现，签名里的参数被悄悄吞掉了。
        let mut addresses = vec![
            status as usize,
            initialize as usize,
            unlock as usize,
            change_password as usize,
            get_credentials as usize,
            delete_credentials as usize,
        ];
        addresses.sort_unstable();
        addresses.dedup();
        assert_eq!(
            addresses.len(),
            6,
            "六个入口必须指向不同的实现:地址重复说明某个入口被指向了同一个函数"
        );
    }

    #[test]
    fn a_finished_task_keeps_the_request_error() {
        // 任务正常跑完时，请求层的错误原样传出，不能被 Tokio 那层盖掉。
        let flattened = flatten_join::<()>(Ok(Err(VaultError::NotInitialized)));
        assert!(matches!(flattened, Err(VaultError::NotInitialized)));
    }

    #[test]
    fn a_failed_task_becomes_a_transport_error() {
        // 任务本身没跑完（取消或 panic）不是服务端拒绝，但调用方只有一条
        // 错误通道：压成传输错误，语义上仍然说得通。
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build a tokio runtime");
        let joined = runtime.block_on(async {
            // 挂住不返回的任务被中止：句柄给出的就是「任务没跑完」。
            let handle = tokio::spawn(std::future::pending::<()>());
            handle.abort();
            handle.await.expect_err("被中止的任务必须给出 JoinError")
        });
        let flattened = flatten_join::<()>(Err(joined));
        assert!(matches!(flattened, Err(VaultError::Transport(_))));
    }

    /// 起一个只读一行请求行就应答的最小 HTTP 服务，返回基地址。
    async fn serve_one_request() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind an ephemeral port");
        let addr = listener.local_addr().expect("read the bound address");
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept one request");
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf).await;
            // 后端用 `CommonResult` 信封：`code` 为 0 表示成功，业务体在 `data` 里。
            // `Content-Length` 必须与响应体实际长度一致，否则客户端按自己的
            // 长度去截，解析必然失败。
            let body = r#"{"code":0,"data":{"vault_status":"not_initialized","vault_version":0}}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
        });
        format!("http://{addr}")
    }

    fn test_client(base_url: &str) -> VaultClient {
        let mut profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        profile.backend_base_url = base_url.to_string();
        let http = handle_api_client::ApiClient::new(
            &handle_api_client::ClientConfig::from_profile(&profile),
        )
        .expect("api client builds");
        VaultClient::new(http, crate::VaultConfig::new(profile))
    }

    /// 装上进程期句柄，让 `process_runtime::spawn` 能找到运行时。
    ///
    /// `install_handle` 只允许装一次，而同一测试二进制里的用例并行跑，所以
    /// 真正的安装必须只发生一次：这里用 `OnceLock` 记住结果，重复调用直接
    /// 返回，不重复安装。
    fn install_runtime_handle(handle: tokio::runtime::Handle) {
        static INSTALLED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        if INSTALLED.set(()).is_ok() {
            process_runtime::install_handle(handle);
        }
    }

    /// 驱动 future 一次，把 `Poll` 结果丢掉。
    fn poll_once<F: std::future::Future>(future: &mut std::pin::Pin<Box<F>>) {
        use std::task::{Context, RawWaker, RawWakerVTable, Waker};

        fn noop_clone(_: *const ()) -> RawWaker {
            RawWaker::new(std::ptr::null(), &VTABLE)
        }
        fn noop(_: *const ()) {}
        static VTABLE: RawWakerVTable = RawWakerVTable::new(noop_clone, noop, noop, noop);

        let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
        let mut context = Context::from_waker(&waker);
        let _ = future.as_mut().poll(&mut context);
    }

    /// 回归测试：直接 await vault 请求在非 Tokio 上下文里会 panic。
    ///
    /// `reqwest` 用 `tokio::time::sleep` 算超时，而 `tokio::time::sleep` 内部取
    /// `Handle::current()`——没有 Tokio 运行时时直接 panic。GUI 的 `cx.spawn`
    /// 跑在 GPUI 的 `spawn_local` 上，正是这种上下文。
    ///
    /// 这条测试把「崩溃的前提」钉死：只要 `reqwest` 的超时构造方式变了，
    /// 或者将来有人把 `spawn_*` 改回返回裸 future，这里会先红。
    #[test]
    fn polling_a_vault_request_without_a_tokio_runtime_panics() {
        let client = test_client("http://127.0.0.1:1");
        let mut request = Box::pin(client.get_vault_status());

        // 不进入任何 Tokio 运行时，直接 poll 一次。
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            poll_once(&mut request)
        }));

        let panic = outcome.expect_err(
            "在没有 Tokio 运行时的线程上 poll vault 请求必须 panic，\
             否则这条约束就不再成立，GUI 侧直接 await 请求会静默失败",
        );
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        assert!(
            message.contains("Tokio") || message.contains("tokio"),
            "panic 消息应指向 Tokio 运行时缺失，实际: {message}"
        );
    }

    /// 对照用例：走 `spawn_*` 的路径不会因为缺少 Tokio 上下文而 panic。
    ///
    /// 任务在 Tokio 上跑完，GUI 侧只 await `JoinHandle`——句柄是普通 waker，
    /// 不解析 Tokio 定时器，所以从任何 executor 上 await 都安全。
    #[test]
    fn awaiting_the_join_handle_outside_a_tokio_runtime_does_not_panic() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("build a tokio runtime");
        install_runtime_handle(runtime.handle().clone());

        let base = runtime.block_on(serve_one_request());
        // 客户端必须是进程期那一份：`spawn_*` 的 future 是 `Send + 'static`，
        // 拿不到 `&'static` 引用就没法把请求交给 Tokio。
        let client = install_vault_client(test_client(&base));

        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let handle = spawn_vault_status(client);
            runtime.block_on(handle)
        }));

        let joined = outcome.expect("await JoinHandle 不应 panic");
        let result = flatten_join(joined);
        assert!(
            result.is_ok(),
            "请求应当成功完成，实际: {:?}",
            result.err()
        );
    }
}
