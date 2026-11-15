# 合并后回归检查任务书

## 背景

上游 `oxideterm` 主线（489 个提交）已合并进本仓库，合并提交为 `92e46c6f4`，双父为
develop 基线 `580c7bf61` 与上游 `344885fde`。

合并只做了编译级验证与少量定向测试，**尚未执行完整回归**。本任务书用于安排后续检查。

当前 HEAD：`92e46c6f4`（未推送）。

## 已知背景事实

| 事实 | 依据 |
| --- | --- |
| 上游 86 个 feat、233 个 fix 提交一次性并入 | `git log --oneline 580c7bf61..344885fde` |
| 内置 RDP/VNC helper crate 与 `oxideterm-acp-adapter` 已被上游删除，改为插件市场分发 | 上游 `7ecf75f2d`；`git diff --name-status 580c7bf61 92e46c6f4 -- crates/oxideterm-rdp-helper crates/oxideterm-vnc-helper crates/oxideterm-acp-adapter` |
| `crates/oxideterm-plugin-registry` 改动约 13000 行，是插件兼容性合同的核心 | `git diff --stat 580c7bf61 92e46c6f4 -- crates/oxideterm-plugin-registry` |
| `crates/oxideterm-public-mcp` 新增 history 分页与存储层 | 同上，`-- crates/oxideterm-public-mcp` |
| 终端侧改动集中在 reflow、tmux、graphics 生命周期 | 同上，`-- crates/oxideterm-terminal crates/alacritty-terminal` |
| develop 自有特性：`taim-member`、`taim-pay`（含 StoreKit）、`app-store-distribution` | `Cargo.toml` members |
| 项目未发布，旧品牌迁移兼容代码应保持删除状态 | `AGENTS.md` |

## 已完成的验证

```
cargo check --workspace --all-targets     # 通过
python3 scripts/quality/audit_i18n.py     # 缺失键 0、占位符不匹配 0
python3 -m unittest scripts.tests.test_package_native   # 33 passed
cargo test -p oxideterm-public-mcp --test http_server  # 3 passed
```

**未执行**：`cargo test --workspace`、`cargo fmt --check`、`cargo clippy`、Nix 构建。

## 检查任务

### 第一优先：全量测试与静态检查

按 `.github/workflows/ci.yml` 的 job 划分执行，与 CI 保持一致：

```sh
cargo check --workspace --all-targets
cargo fmt --check
cargo test --workspace
cargo test -p zed-xim --features x11rb-client --lib --locked
python3 scripts/quality/audit_i18n.py
python3 -m unittest scripts.tests.test_package_native scripts.tests.test_verify_native_package scripts.tests.test_compose_release_notes
node --test scripts/quality/tests/*.test.cjs scripts/automation/tests/*.test.cjs
```

失败时逐条判断根因：合并引入的真实缺陷、上游自身的问题，还是环境限制（缺少系统依赖、
网络、真机 GPU/IME 等）。不要为了让检查通过而弱化测试或静默跳过。

### 第二优先：高影响 crate 定向回归

这些 crate 的合同在合并中变化最大，失败时优先怀疑合并：

```sh
cargo test -p oxideterm-plugin-registry      # 插件版本选择、目录、安装校验
cargo test -p oxideterm-remote-desktop       # helper 协议、provider 清单
cargo test -p oxideterm-editor-syntax        # 动态语言插件、嵌入语法
cargo test -p oxideterm-gpui-editor          # 语法加载与文档刷新
cargo test -p oxideterm-plugin-host-api
cargo test -p oxideterm-plugin-wasm-runtime
cargo test -p oxideterm-ai                   # AiChatStreamConfig 新字段
cargo test -p oxideterm-terminal             # reflow、tmux
cargo test -p oxideterm-gpui-terminal
```

插件相关检查前先读 `.agents/skills/taim-plugin-compatibility/SKILL.md`，它记录了
宿主与插件之间的兼容性边界。

### 第三优先：品牌一致性复查

合并带入了大量上游文件，容易遗漏旧品牌。检查范围与 `AGENTS.md` 的
「上游合并与品牌一致性」一节一致：

```sh
# 用户可见文案（应为空）
grep -rn "OxideTerm" crates/ --include="*.rs" | grep -v "gpui-ce\|alacritty-terminal\|russh-sftp\|/vte/"
grep -rn "OxideTerm" crates/oxideterm-i18n/locales/
grep -rn "OxideTerm" docs/ scripts/ --include="*.md" --include="*.py" --include="*.sh"

# 二进制名与环境变量前缀（应为空）
grep -rn "oxideterm-native\|oxideterm-update-helper\|oxideterm-rdp-helper\|oxideterm-vnc-helper" \
  crates/ scripts/ docs/ .vscode/ nix/ flake.nix
grep -rn "OXIDETERM_" crates/ scripts/ --include="*.rs" --include="*.py" --include="*.sh"
```

**允许保留**（属于上游归属声明，不得改写）：

- 内部 crate 名 `crates/oxideterm-*` 与 Rust 模块命名空间 `oxideterm_*`
- vendored 目录的补丁账本 `crates/gpui-ce/gpui/OXIDETERM_PATCHES.md`、
  `crates/vte/OXIDETERM_PATCHES.md`、`crates/russh-sftp/OXIDETERM_PATCHES.md`
- `LEGAL.md`、`FORK.md`、`NOTICE`、`THIRD_PARTY_NOTICES.md` 中的上游署名与商标声明
- 插件协议标识符 `oxideterm-mosh`、`oxideterm-remote-desktop`、`oxideterm-security-key`
  （这些是已发布插件清单的合同字段，改动会破坏已安装插件的兼容性）

### 第四优先：Nix 打包

合并中我改写了 Nix 品牌（`pname`、二进制名、桌面项、`programs.taim`、flake 属性名），
这部分**没有经过实际构建验证**：

```sh
nix build .#taim -L --show-trace
nix flake check -L
```

确认 `result/bin/taim-native` 可运行，且 `result/bin/taim` 的 CLI 包装器用
`TAIM_CLI_BIN` 指向 CLI（Rust 侧 `crates/oxideterm-gpui-app/src/workspace/settings/cli_companion.rs`
读取的就是这个变量名）。

### 第五优先：人工验收

以下变更无法靠自动化测试覆盖，需要真机确认：

| 范围 | 验收点 |
| --- | --- |
| 终端 reflow | 改变窗口宽度后 scrollback 不丢失，缩回后 scrollback 上限恢复 |
| 终端清屏 | 清屏后提示行保留，光标位置正确，屏外输入不丢失 |
| Kitty / Sixel 图形 | 图片生命周期、动画、HiDPI 渲染正常 |
| 远程桌面 | RDP/VNC 由插件市场提供，未安装插件时连接表单有明确缺失提示 |
| 编辑器 | Markdown 默认预览、远程文件访问、终端上下文联动 |
| 已知主机管理 | 替换变更的 host key 有确认流程 |
| GPU 渲染 | 非一致性适配器（PanVK）下 GPU 渲染可用 |
| 外壳集成 | 远程 shell 集成升级引导正确 |

## 边界

- 本轮**不推送**。所有修复以独立提交落地，便于最终 squash。
- 不为通过检查而删改测试、放宽断言、增加跳过分支或静默降级。
- 不为旧品牌新增迁移标记、兼容分支或回退路径。项目未发布，旧品牌应直接改掉。
- 不改动 `crates/oxideterm-*` 内部 crate 名与 `oxideterm_*` 模块命名空间。
- 修复前先确认根因，不默认接受「合并导致」的推断。

## 交付物

1. 每项检查的结论：通过 / 失败（附失败输出与根因判断）/ 环境受限无法执行。
2. 失败项的修复提交，中文提交说明，遵循 `AGENTS.md` 的提交前评审要求。
3. 一份最终结论，说明合并是否可以推送。
