//! 测试进程需要的进程期装配。
//!
//! 应用在 `main.rs` 里装上 Tokio 运行时与后端 HTTP 客户端；测试进程不走
//! `main`，两者都不存在。工作区里凡是要发后端请求的路径（托管模型目录、
//! 帐号信息、支付目录）在缺少客户端时会 panic，整个用例跟着失败，而且失败
//! 与否取决于机器的钥匙串里有没有会话，测试结果因此不可复现。
//!
//! 这里装一份与 `main.rs` 同源的即可：请求不会真的发出去（用例不碰网络），
//! 但运行时与客户端存在，任务能跑到「拿不到结果」那一步。

/// 装上进程期运行时与 HTTP 客户端。
///
/// 必须在测试进程启动时就装好，而不是由各用例自己调用：`WorkspaceApp::new`
/// 在构造阶段就会发后端请求，忘记调用的用例会在构造窗口时 panic。安装入口
/// 走 `#[ctor]`，保证任何用例开始前都已完成。
///
/// `install_handle` 与 `install_api_client` 都只允许装一次，而同一测试二进制
/// 里的用例并行跑，所以真正的安装必须只发生一次：这里用 `OnceLock` 记住
/// 结果，重复调用直接返回。
pub(in crate::workspace) fn install_test_runtime() {
    static INSTALLED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    INSTALLED.get_or_init(|| {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("测试用的 Tokio 运行时必须能建起来");
        // 运行时本身要活到测试进程结束：`install_handle` 只存句柄，
        // 运行时被释放后任务无处可跑。
        let leaked = Box::leak(Box::new(runtime));
        process_runtime::install_handle(leaked.handle().clone());
        let env = base_config::TaimEnv::from_env().unwrap_or(base_config::TaimEnv::Prod);
        process_runtime::install_api_client(&base_config::ApiProfile::for_env(env))
            .expect("测试用的 API 客户端必须能建起来");
    });
}

#[ctor::ctor(unsafe)]
fn install_test_runtime_at_process_start() {
    install_test_runtime();
}
