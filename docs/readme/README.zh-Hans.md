<h1 align="center">⚡ Taim</h1>

<p align="center">
  <strong>面向远程服务器、带 AI 能力的原生运维工作区 —— 纯 Rust 原生应用</strong>
  <br>
  SSH、Mosh、Telnet、串口、RDP/VNC、SFTP、端口转发 和轻量编辑，集中在一个原生工作区。
  <br>
  GPU 直接渲染。免费，无需注册。
  <br>
  <strong>不使用 Electron。 不捆绑 WebView。不采集遥测。无需订阅。BYOK 优先。纯 Rust SSH，不依赖 OpenSSL/libssh2。</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-2.0.30-blue" alt="版本">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="平台">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="许可证">
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange" alt="Rust 2024">
  <img src="https://img.shields.io/badge/ui-GPUI-green" alt="GPUI">
</p>

<p align="center">
  <sub>开源、本地优先，使用 GPUI 进行 GPU 渲染。</sub>
</p>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.zh-Hans.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.es.md">Español</a> | <a href="README.it.md">Italiano</a> | <a href="README.pt-BR.md">Português</a> | <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <img src="../../docs/media/taim-native-hero.png" alt="Taim 功能概览" width="920">
</p>

[![下载量](https://img.shields.io/github/downloads/AnalyseDeCircuit/oxideterm/total)](https://github.com/AnalyseDeCircuit/oxideterm/releases)

[**下载**](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest) ·
[**文档**](https://oxideterm.app) ·
[**更新日志**](../../.github/release-notes/stable-changelog.md) ·
[**报告问题**](https://github.com/AnalyseDeCircuit/oxideterm/issues) ·
[**微信交流群**](https://github.com/AnalyseDeCircuit/oxideterm/issues/752) ·
[**LINUX DO 社区**](https://linux.do/)

> **Note — Taim is a fork.** This project is distributed by **Lytton** (China) as an independent product named **Taim**. It is derived from the upstream open-source project **OxideTerm** (original author **AnalyseDeCircuit**), licensed under **GPL-3.0-only**. The GPL-3.0 license text continues to govern every copy of this distribution. See [`LEGAL.md`](../../LEGAL.md) for the user-facing legal notice and see [`FORK.md`](../../FORK.md) for the project-level fork manifest covering upstream attribution, downstream redistribution obligations, trademarks, and issue triage. The upstream repository is at <https://github.com/AnalyseDeCircuit/OxideTerm>; Taim source is published at <https://gitee.com/lyttonlee/taim-app>.

---

## Taim 是什么

Taim 是面向 SSH 与远程运维的开源工作区。终端、文件、端口转发、主机工具和远程桌面都集中在同一个工作区中。

**你可以做什么：**

- 在同一个工作区中管理 SSH、Mosh、Telnet、串口、RDP/VNC、SFTP、端口转发、本地 Shell 与轻量编辑
- 通过 Grace Period 重连机制，应对短暂网络中断并维持远程工作
- 使用你自己的 AI 服务商，让 Taim Copilot 检查活动会话并执行经过批准的工作区操作

连接信息与运维数据始终由你掌控。Taim Copilot 使用你自己的 AI 服务商，无需注册账户。

---

<details>
<summary><b>与 Taim 1.x 的内存对比</b></summary>

从 Tauri（1.x）迁移到原生 GPUI（2.0）前后的空闲内存。1.x 的数值包含其 WebView 进程。

| 平台 | 1.x（Tauri） | 2.0（原生） | 降幅 |
|---|---:|---:|---:|
| macOS | 318.7 MB | 81.3 MB | 74% |
| Windows | 182.4 MB | 23.5 MB | 87% |

![系统进程监视器中 Taim 1.x 与 2.0 的空闲内存](../../docs/screenshots/oxideterm-memory-comparison.png)

</details>

---

## 为什么选择 Taim？

| 如果你关注…… | Taim 提供…… |
|---|---|
| 一个远程节点，多种工具 | 终端、SFTP、端口转发、RDP/VNC、trzsz、原生 IDE、监控和 Taim Copilot AI 都归属于同一工作区 |
| 没有 Electron 或捆绑 WebView 的桌面应用 | GPUI 直接在 GPU 表面绘制界面，无需附带浏览器运行时 |
| 本地优先的运维流程 | SSH、Telnet、SFTP、转发、RDP/VNC、本地 Shell、串口终端和配置无需注册即可使用 |
| 自带密钥的 Taim Copilot AI，而非平台额度 | Taim Copilot 使用你的 OpenAI、Anthropic、Gemini、Ollama 或 OpenAI 兼容端点，并支持 MCP、本地 RAG、按服务商适配的推理控制和经批准的工作区操作 |
| 重连稳定性 | Grace Period 会在替换连接前探测旧连接 30 秒，让 TUI 应用能穿越短暂的网络中断 |
| 纯 Rust SSH 与凭证安全 | SSH 栈通过 `russh` + `ring` 提供，不依赖 OpenSSL/libssh2；已保存凭证使用系统钥匙串，`.taim` 包使用 ChaCha20-Poly1305 + Argon2id |


---

## 截图

以下截图展示了 Taim 的终端、文件、编辑与端口转发工作流。

截图中的连接、监听端口、文件和编辑器内容均为演示数据。

### 首页

从首页重新打开已保存的连接、打开本地终端，或导入连接。

![Taim 首页，展示已保存的连接和快捷操作](../../docs/screenshots/welcome.png)

### 混合工作区

把 SSH 终端、本地终端、Markdown 笔记和 SFTP 放进同一个标签页。本机与不同服务器的页面可以自由组合，最多支持 16 个窗格。

![组合 SSH、本地终端、笔记和 SFTP 的四窗格工作区](../../docs/screenshots/mixed-workspace.png)

### 会话管理器

按分组整理已保存的连接，也可以从 SSH 配置或其他客户端导入。

![按分组展示演示连接的会话管理器](../../docs/screenshots/session-manager.png)

### 终端

一个 SSH 会话。侧边栏列出了这台服务器上可以打开的内容：更多终端、SFTP、IDE 和端口转发。

![带彩色输出的 SSH 终端，侧边栏显示连接操作](../../docs/screenshots/terminal/SSHTERMINAL.png)

### 文件

本地和远程文件夹左右并排，传输队列在下方。

![带传输队列的 SFTP 双栏文件管理器](../../docs/screenshots/sftp/sftp.png)

### IDE

打开远程项目，在标签页中编辑文件。

![在内置 IDE 中打开的远程项目](../../docs/screenshots/miniIDE/miniide.png)

### 端口转发

Taim 会列出服务器上正在监听的端口。点一下就能转发其中任意一个，也可以用快速转发打开 Jupyter 这类常用工具。

![端口转发页面，显示快速转发选项和远程监听端口列表](../../docs/screenshots/PORTFORWARD/PORTFORWARD.png)

### 远程桌面

在工作区标签页中打开 RDP 桌面，下方可调整显示大小或重新连接。

![在 Taim 工作区中打开的 RDP 远程桌面](../../docs/screenshots/rdp-desktop.png)

### 插件管理器

管理已安装的插件，按类别浏览插件市场。

![插件管理器中的已安装插件列表和分类筛选](../../docs/screenshots/plugin-manager.png)

### 云同步

查看加密自托管同步的状态和历史。

![云同步概览，展示演示版本信息和近期活动](../../docs/screenshots/cloud-sync.png)

<details>
<summary><b>观看如何编辑 Docker 容器中的文件</b></summary>

![在 Taim 中编辑并保存 Docker 容器里的文件](../../docs/media/container-file-edit.gif)

</details>


---

## 为远程运维而设计

Taim 将连接、文件、转发、主机工具、自动化与 AI 上下文放在同一个 Rust 工作区中。各项工具共享同一台服务器的身份与会话生命周期。

| 方面 | 捆绑浏览器的方案 | Taim |
|---|---|---|
| **渲染** | 浏览器引擎与网页布局 | GPU 表面上的 GPUI |
| **终端数据流** | WebSocket → JavaScript 事件循环 → xterm.js | Rust 输入 → `TerminalState` 变更 → GPUI 渲染 |
| **连接生命周期** | 分散在前端与后端层 | 单一进程内连接与重连流水线 |
| **AI 上下文** | 通过应用桥接复制 | 在用户批准下从活动工作区构建 |
| **插件运行时** | 浏览器脚本环境 | manifest-only、能力受限的 WASM 与需要信任判断的进程路径 |
| **CLI** | 需要桌面应用正在运行 | 独立二进制，直接链接 crate |
| **运行时边界** | 桌面外壳加浏览器运行时 | 不带捆绑浏览器运行时的原生进程 |


---

## 功能

| 类别 | 功能 |
|---|---|
| **会话管理器与导入** | 搜索、排序、分组并嵌套已保存的连接，支持标签、颜色、图标与备注；可从 `~/.ssh/config`（含 `Match`、`ProxyJump` 与 `RemoteCommand`）或从 SecureCRT、Xshell、Termius、MobaXterm、WindTerm、Electerm、FinalShell、XTerminal 导入，保存前可预览；导入的主机会随配置文件保持更新，已保存的连接也可以再次导出 |
| **便携版与安装渠道** | Windows 提供 x64/ARM64 安装程序与便携版 `.zip`，macOS 提供 DMG 与 app 压缩包，Linux 提供 AppImage、`.deb` 与 `.rpm`；发布资源附带签名与用于校验的 `sha256sums.txt`，Nix 用户可执行 `nix build .#taim` |
| **命令栏与补全** | 底部命令栏支持多行输入、历史记录、内置及自定义命令补全、快捷命令分组置顶，以及保留退出状态的命令折叠 |
| **终端与连接** | 本地 Shell、SSH、Mosh、Telnet、串口、分屏、自由输入模式、可配置会话日志、带窗格布局与可拖拽分隔线的原生 tmux -CC 控制模式、命名广播组、高级多目标命令发送、多跳路由与稳定重连 |
| **文件与远程编辑** | SFTP、传输队列、收藏夹、安全写入、项目树与多标签编辑 |
| **转发与网络** | 本地、远程与动态 SOCKS5 转发、已保存规则与 Socket 调试 |
| **主机运维与远程桌面** | 监控、进程、服务、日志、端口、任务、磁盘、软件包、容器、tmux、RDP 与 VNC |
| **Taim Copilot 与自动化** | 自有 AI 服务商、MCP、本地 RAG、Agent Skills、已批准操作、加密云同步与 CLI |
| **扩展与个性化** | manifest-only、WASM 与进程插件、自定义标签页、快速命令、主题、背景图片、快捷键与 11 种界面语言 |

---

## 功能明细

标有 *（插件）* 的功能需要在应用内的插件市场安装。

### 工作区

- 会话管理器：搜索、排序、分组、导入和导出已保存的连接，支持嵌套分组、标签、颜色、图标和备注
- 从 `~/.ssh/config` 导入，支持 `Match` 块、`ProxyJump` 链和 `RemoteCommand`，导入的主机会随配置文件保持更新
- 从 SecureCRT、Xshell、Termius、MobaXterm、WindTerm、Electerm、FinalShell 和 XTerminal（SSH）导入，保存前可预览
- 标签页范围：只显示全部标签页、全局页面、本地终端或某一台服务器，隐藏的会话照常运行
- 一个标签页最多容纳 16 个窗格，终端、SFTP、IDE、端口转发、笔记、设置和远程桌面可以混排
- 分离窗口：把标签页移到独立窗口再移回来，会话不会中断
- 把 2–16 个已打开的终端平铺成网格，无需重新连接
- 命令面板可查找操作和已保存的连接；禅模式只保留当前页面，方便专注
- 已保存的本地终端配置，各自带有 Shell、起始目录和图标
- 启动时恢复工作区、窗口大小、全屏状态和所在显示器

### 终端

- 自动检测本地 Shell：常见的 Unix Shell、命令提示符、Windows PowerShell、PowerShell Core、Git Bash 和 Nushell
- 分屏带可拖动的分隔线，新的本地分屏会沿用原窗格的工作目录
- 搜索支持正则表达式、大小写匹配和多行查询，每个窗格各自保留搜索状态
- Shell 集成支持 Bash、Zsh、Fish、Nushell 和 PowerShell，记录工作目录、退出码和命令标记，并可从应用内安装到远程服务器
- 命令折叠：收起已执行完毕的命令输出，同时保留它的退出状态
- 底部命令栏支持多行输入、历史记录、内置及自定义命令补全和快捷命令
- 模糊匹配的历史建议，以及可选的按连接保存、重启后依然保留的历史记录
- 自由输入模式：用鼠标编辑当前命令
- 多行粘贴在发送前可以先编辑，支持撤销和去除代码围栏
- 终端触发器：输出中匹配到文本或正则表达式后，发送输入、运行快捷命令、启动程序，或把匹配内容变成可点击的操作
- 语义着色会给没有颜色的输出上色，例如错误、Git 状态、权限、地址和日期；另有关键词与正则高亮
- 可点击的 URL 和文件路径、精确到毫秒的逐行时间戳，以及标签页上的未读输出标记
- Sixel 和 Kitty 图形，包括 Kitty 动画
- 原生 `tmux -CC` 控制模式，支持窗格布局和可拖动的分隔线
- 同步组可以把你的输入同时发到多个终端；命令发送器能按节奏、间隔和重复次数发送文本或十六进制数据
- 快捷命令支持分组、置顶、文本/选项/保密参数，以及控制在哪些主机上显示的规则
- 会话日志支持文件名模板、大小和保留期限以及可选的 ANSI 控制码；另有 `.cast` 录制和内置播放器
- 复制、剪切和粘贴可以直接作用于 Vim、Neovim 或 Emacs 中的选区，本地和受支持的 SSH 会话都能用
- 按连接设置 Backspace 和 Delete 键发送的序列以及文本编码

### 连接

- SSH 登录方式：密码、私钥、OpenSSH 证书、托管密钥、SSH Agent、键盘交互式认证或 Kerberos
- SSH Agent 支持自动发现或自定义端点（macOS 和 Linux 上为 `SSH_AUTH_SOCK`，Windows 上为 `\\.\pipe\openssh-ssh-agent`），也支持 Agent 转发
- 支持 Ed25519、RSA 和 ECDSA 密钥以及 ChaCha20-Poly1305 和 AES-GCM 加密算法，可以调整算法顺序，并提供旧版服务器兼容选项
- 出现匹配的验证提示时，自动生成并填入 TOTP 验证码，服务器和每台跳板机都适用
- FIDO 安全密钥（`ed25519-sk`、`ecdsa-sk`），带 PIN 和触摸提示 *（插件）*
- 多级跳板机链路，每一跳单独认证；支持 HTTP CONNECT 和 SOCKS5 上游代理以及 ProxyCommand
- 宽限期重连：在新连接上恢复端口转发、继续传输并重新打开编辑器中的文件
- 每台服务器共用一条连接，或让每个新终端单独认证
- X11 转发，可选受信任或不受信任模式
- 不保存也能临时连接；`ssh://`、`telnet://`、`mosh://`、`rdp://` 和 `vnc://` 链接可以直接在应用中打开
- Mosh，支持自适应的本地回显预测 *（插件）*
- Telnet，支持选项协商、代理路由和可配置的换行符
- 串口：可设置波特率、数据位、校验位、停止位和流控，支持十六进制收发以及 Break、DTR 和 RTS 控制
- 蓝牙 BLE 终端，通过 Nordic UART Service 或自定义 GATT 特征通信

### 文件与传输

- 本地与远程双栏文件管理器，带收藏夹、路径补全，以及列表或树形视图
- 按连接保存成对的本地与远程路径书签
- 传输队列支持并行传输、限速、剩余时间、暂停、继续和重试；中断的 SFTP 传输在重启后会以暂停状态恢复
- 遇到冲突时可以选择覆盖、跳过或重命名，既可只针对一个文件，也可应用到全部
- 主机缺少 SFTP 子系统时，SFTP 会自动回退到 SCP
- 独立的 SFTP 连接，以及经由应用中转的服务器间传输
- FTP 和显式 FTPS
- 把文件拖到 SSH 终端上，即可上传到该终端的当前目录
- 在远程 Shell 中使用 `trz`/`tsz`（trzsz）和 `rz`/`sz`（ZMODEM）；串口连接支持 XMODEM、YMODEM 和 ZMODEM
- 预览文本、代码、Markdown、图片、音频、视频、十六进制数据和字体
- PDF、SQLite、证书和二进制文件查看器 *（插件）*
- 从终端跳到 SFTP 中的同一目录，也能把 SFTP 目录发回终端

### 编辑器与 IDE

- 通过 SFTP、纯 Shell 命令或远程 Agent 打开远程 IDE，远程 Agent 还提供符号索引、补全和文件监视
- 把空闲的终端转换成 IDE，沿用同样的用户、容器和目录
- 多标签页、支持多选的项目文件树、项目搜索，以及支持正则表达式和捕获组的查找替换
- 可编辑最大 100 MiB 的文件，并保留编码、BOM 和换行符
- 安全保存与冲突处理，可选在切换标签页时自动保存
- 重启后恢复已打开的文件和未保存的修改
- Git 视图：分支、工作树、暂存、历史、领先/落后提交数，以及合并或变基状态
- 识别并运行项目任务
- 内置 15 种语言的语法高亮，另有 20 多种语言可通过插件添加 *（插件）*
- Markdown 预览，支持表格、公式和脚注

### 端口转发与网络

- 本地、远程和动态（SOCKS5）转发，规则可以保存，并能随连接自动启动
- 自动检测服务器上正在监听的端口，一键转发
- 独立的 SSH 隧道，无需打开终端就能运行，也可以随应用启动
- 重连后自动恢复端口转发，手动停止的规则保持停止
- 应用级代理设置；应用的网络请求使用系统信任的证书（包括企业 CA）
- 连接拓扑视图和临时 Socket 调试

### 远程桌面

- RDP 和 VNC，支持键盘、鼠标、剪贴板、缩放和重连 *（插件）*
- RDP 多显示器布局和网络质量配置 *（插件）*
- 基于 VeNCrypt TLS 的 VNC *（插件）*
- 通过 SSH 跳板机连接 RDP 和 VNC *（插件）*
- 用内置查看器运行 WSLg 图形应用（Windows）

### 主机工具

- 适用于本机和任意 SSH 服务器
- CPU、内存、交换分区、磁盘、网络、负载和延迟，带趋势图
- 进程（发送信号、暂停与继续、调整 nice 值）、服务（systemd、launchd、BSD 和 Windows 服务）、计划任务和软件包；Windows 上还可以用 winget 升级和卸载
- 支持预设和跟随模式的日志、带公网暴露提示的监听端口，以及带空间不足警告的文件系统
- Docker 容器：状态、端口、启动、停止、重启和日志
- GPU 和 NPU 监控，支持 NVIDIA、AMD ROCm、海光 DCU、华为昇腾、Intel XPU、摩尔线程 MUSA 和寒武纪
- tmux、Zellij 和 Herdr 会话：附加、新建、拆分和重命名
- 连接池和连接矩阵面板，以及终端工具栏中的 SSH 延迟显示

### Taim Copilot AI

- 支持 OpenAI（包括 Responses API）、Anthropic、Gemini、DeepSeek、xAI Grok、小米 MiMo、Ollama 以及任何兼容 OpenAI 的端点，并可调节思考强度
- 读取你选定的终端、文件和设置作为上下文，并通过工具执行命令、操作交互式程序、编辑文件和传输数据
- 只读、默认和免审批三种模式，可按类别设置工具权限和命令策略规则，破坏性或涉及凭据的命令会被额外审查
- 图片附件、对话分支、消息编辑和排队追问
- 并行工作的子代理、后台任务，以及中断后能继续执行的任务
- 通过 ACP 接入 Codex 和 Claude Code，并提供 OpenCode、Antigravity、Cursor、Grok Build、GitHub Copilot CLI、Qwen Code 和 Kimi CLI 的启动器 *（插件）*
- 通过 stdio、Streamable HTTP 或旧版 SSE 连接 MCP 服务器
- 外部 MCP 控制：让编辑器和其他 AI 工具通过 Taim 使用你保存的连接，权限按工具组授予，随时可以撤销
- [Agent Skills](../../docs/agent-skills.md)（`SKILL.md`），支持 `/skill-name` 补全
- Markdown 笔记知识库，结合 BM25 关键词检索和 HNSW 向量检索，支持中日韩分词，预览中可显示 Mermaid 图表

### 安全

- 应用锁，支持 Touch ID（macOS）或 Windows Hello（Windows），锁定期间连接照常运行
- 提权凭据：sudo 或 su 提示出现时提供已保存的密码，可限定到本机、单个连接或主机匹配规则，两步验证提示还可附带 TOTP
- 操作审计，支持筛选、保留期限，以及导出为 JSON 或 CSV
- 加密的会话录制，支持回放、拖动进度和倍速
- 插件启用前需要先审查它的权限

### 同步与备份

- 云同步支持 WebDAV、S3 兼容存储（包括阿里云 OSS）、Git 仓库、GitHub Gist、Dropbox、OneDrive、Google Drive 或 HTTP JSON
- 自选同步内容，合并多台设备上的修改，并逐一处理冲突
- 回滚备份，以及从中断的同步中恢复
- 加密的 `.taim` 便携包，可迁移连接、端口转发、设置、快捷命令和密钥，导入时可以选择跳过、重命名、替换或合并
- 便携模式：直接从文件夹运行，带独立的加密密钥库
- 应用内更新，可选稳定版或 Beta 通道

### 个性化

- 浅色、深色或跟随系统的外观，应用主题和终端主题分开设置，并带主题编辑器
- 背景支持图片、动图和视频，可以叠加雾光、粒子、流星、水面焦散等生成特效，另有额外的素材包 *（插件）*
- 窗口透明度和圆角样式
- 字体栈，支持单独的中日韩字体、连字和字重；编辑器排版可以单独设置
- 界面缩放、光标样式、内边距和动效设置
- 自定义快捷键；设置项可以搜索，页面布局可以重新排列
- 11 种界面语言，支持输入法和双向文本

### 插件

| 类型 | 运行方式 | 能访问的范围 |
|---|---|---|
| **清单** | 声明式扩展 | 无；不运行任何代码 |
| **WASM** | Wasmtime/WASI 或独立辅助进程 | 仅限被授予的主机能力 |
| **进程** | 普通本地进程 | 与本地程序相同，不受操作系统沙箱限制 |

请只安装来自可信来源的进程插件。为 Taim 1.x 编写的插件可能仍会出现在列表中，但 2.x 不会运行它们。

---

<div align="center">

<a href="../../docs/media/ai-terminal-demo.mp4">
  <img src="../../docs/media/ai-terminal-demo.gif" alt="Taim Copilot 在 Taim 中打开终端" width="920">
</a>

*观看 Taim Copilot 按照用户请求在 Taim 中打开一个终端。*

</div>

---

## 安装

[下载最新版本](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest)

| 操作系统 | x64 | ARM64 |
|---|---|---|
| **macOS** | DMG（Intel） | DMG（Apple Silicon） |
| **Windows** | 安装程序（`.exe`）· 便携版（`.zip`） | 安装程序（`.exe`）· 便携版（`.zip`） |
| **Linux** | AppImage · `.deb` · `.rpm` | AppImage · `.deb` · `.rpm` |

发布页面还提供便携版压缩包、签名，以及用于校验下载的 `sha256sums.txt` 文件。

### macOS

如果手动安装 DMG 时 Gatekeeper 阻止打开应用，请移除隔离标记：

```bash
xattr -cr /Applications/Taim.app
```

### Windows

如果手动运行 `.exe` 安装程序时 SmartScreen 显示警告，请选择 **更多信息 → 仍要运行**。

### Linux

```bash
# AppImage
chmod +x Taim_*_linux_*.AppImage && ./Taim_*_linux_*.AppImage

# Debian / Ubuntu
sudo dpkg -i Taim_*_linux_*.deb && sudo apt-get install -f

# Fedora / RHEL-compatible
sudo dnf install ./Taim_*_linux_*.rpm

```

### 窗口无法正常绘制时

在环境变量中设置 `TAIM_RENDER_PROFILE=compatibility`，然后重新启动 Taim。

### 快速上手

1. 打开 **会话管理器** 添加服务器，或从 `~/.ssh/config` 导入主机。
2. 连接服务器，打开终端。
3. 在同一台服务器上打开 SFTP、端口转发或 IDE。
4. 如需使用 Taim Copilot，请在 **设置** 中添加 AI 服务商。

---

需要从源码构建？请继续阅读下方的“从源码运行”章节。

---

## 内部实现

Taim 将终端、SSH、Telnet、RDP、VNC、SFTP、转发、IDE、AI、插件和 CLI 整合在同一套 Rust 架构中。下方列出了面向开发者的技术细节。

<details>
<summary><strong>架构、SSH 内部、GPUI 外壳、重连、AI、插件与更多细节</strong></summary>
<br>

### 核心进程内直连，无 WebView 桥接

```text
GPUI 渲染循环
  WorkspaceApp / 标签页界面 / GPUI 视图
        │ 进程内 Arc<> / async
领域 Crate
  NodeRouter → SshConnectionRegistry
  TerminalState ← SSH PTY channel
  SftpSession / ForwardingRuntime / IdeWorkspace
  Ai/ACP Entities / CloudSync / Plugin Runtimes
```

界面与 SSH/终端后端之间没有序列化边界。终端字节直接修改 `TerminalState`，GPUI 读取状态并发出 GPU 绘制命令。

### 纯 Rust SSH — russh (ring)

- **SSH 栈不依赖 OpenSSL/libssh2**：SSH 密码学能力由 `ring` 提供
- 完整 SSH2：密钥交换、channel、SFTP 子系统和端口转发
- ChaCha20-Poly1305 / AES-GCM、Ed25519/RSA/ECDSA 密钥
- SSH Agent：Unix `SSH_AUTH_SOCK` 与 Windows `\\.\pipe\openssh-ssh-agent`
- 多跳 ProxyJump，每一跳独立认证

### Grace Period 智能重连

1. 通过 SSH keepalive 检测连接超时，没有 JavaScript timer throttle
2. 快照终端 pane、SFTP 传输、端口转发和 IDE 文件状态
3. **Grace Period**：先探测旧连接 30 秒，网络切换时 TUI 应用有机会原地存活
4. 旧连接无法恢复时，新 SSH 连接会恢复转发，并按传输策略重试或续传，再重新打开 IDE 文件

Pipeline: `queued → snapshot → grace-period → ssh-connect → await-terminal → restore-forwards → retry-or-resume-transfers → restore-ide → verify → done`

### SSH 连接池与节点路由

- 默认模式下，一个物理 SSH 连接可被 terminal、SFTP、port forward 和 IDE 共享；终端按策略也可以使用独占连接
- 每条连接都有 `connecting → active → idle → link_down → reconnecting` 状态机
- UI 只按 `nodeId` 操作，`NodeRouter` 原子解析到底层 `connectionId`
- `NodeRuntimeStore` 保存进程内节点运行时状态并导出拓扑快照；由工作区 helper 将快照写入 `session_tree.json`，启动时重新构建运行中的句柄
- 跳板机失效会级联标记下游节点为 `link_down`

### Taim Copilot AI

Taim Copilot 采用 BYOK 模式，并在进程内构建上下文：

- 提供商：OpenAI、Anthropic、Gemini、Ollama 或任意 OpenAI 兼容端点
- MCP：stdio 与 SSE 传输，支持工具发现与调用
- RAG：BM25 全文检索、HNSW 向量索引、RRF 融合与 CJK 双字词分词器
- 发往提供商的消息会过滤凭证模式；工作区上下文与操作仍由用户控制
- API 密钥存入系统钥匙串，并明确排除在结构化日志和桌面核心消息负载之外

### GPUI 桌面外壳

整个 UI 使用 GPUI 直接绘制，没有 DOM/CSS/JavaScript 渲染管线：

- 工作区标签类型：本地终端、SSH、Telnet、串口、RDP、VNC、SFTP、IDE、Forwards、Settings、Plugin、Topology 等
- 二叉窗格树与可拖拽分隔条，每个终端标签最多 4 个窗格
- 命令面板、全局快捷键和侧边栏都使用 GPUI primitive
- 即时模式渲染直接响应 Rust 状态变化，无需序列化往返

### 终端状态与渲染

终端渲染先建模为 Rust 状态，再由 GPUI 绘制：

- PTY 输出进入 `TerminalState`；scrollback、光标、选择区、marks 和搜索状态都保留在 Rust 中
- 渲染策略可在 Boost、Normal、Idle 之间切换，不需要等待浏览器事件循环配合
- Sixel 与 Kitty graphics 作为终端持有的资源跟踪，而不是 DOM node 或 canvas overlay
- 分屏窗格共享同一套工作区状态，标签恢复与重连可以一起快照终端拓扑

### SFTP 与 IDE 工作区

远程文件属于同一个 node 工作区，而不是割裂的附属功能：

- SFTP session 通过 `NodeRouter` 和连接代次解析；重连时可以重新获取有效 session，但旧代次操作不会被新连接静默替换
- 传输队列独立跟踪方向、进度、重试状态和限速，不依赖当前可见文件 pane
- IDE 标签页同时保存未保存缓冲区、远程路径、冲突状态和恢复元数据
- 后端支持时，远程写入走 staged/atomic 行为，减少普通编辑流程里的半写入文件

### 插件、CLI 与诊断

原生分支把扩展和支持功能保持在 Rust 原生边界内：

- 插件支持 manifest-only、WASM 和普通进程三种路径。WASM 使用内置的 Wasmtime/WASI 运行时；进程插件是没有操作系统级沙箱的本地进程，需要单独判断信任边界。
- CLI 直接链接领域 crate，覆盖 doctor、settings、connections、forwards、便携包、备份和报告
- 诊断优先输出计数、路径、功能标志与脱敏提示，避免暴露带秘密的原始 payload
- 会修改状态的 CLI 流程使用 dry-run 计划、`--yes` guards 和回滚备份

### 端口转发 — 无锁 I/O

- Local `-L`、Remote `-R`、Dynamic SOCKS5 `-D`
- SSH Channel 由单一 `ssh_io` task 持有，避免 `Arc<Mutex<Channel>>`
- 支持重连自动恢复、死亡上报和空闲超时

### trzsz 内联文件传输

trzsz 继续走终端数据流，不需要额外端口或远端 agent：

- 上传/下载复用已有 terminal stream
- 可穿透 ProxyJump 链路
- 原生文件选择器不受浏览器内存限制
- 支持双向传输、目录传输和可配置限制

### `.taim` 加密导出

- **ChaCha20-Poly1305 AEAD** 认证加密
- **Argon2id KDF**：256 MB memory cost、4 iterations，提升 GPU 暴力破解成本
- 覆盖 connections、forwards、settings、快捷命令、插件设置和便携密钥

</details>


---

## 从源码运行

**要求：**Rust 工具链（2024 Edition）以及能够运行 GPUI 的桌面环境。

```sh
cargo run
TAIM_RENDER_PROFILE=compatibility cargo run
./scripts/build/build-cli.sh
./scripts/build/build-agent.sh
```

CLI 二进制输出到 `crates/oxideterm-gpui-app/resources/cli-bin/<target-triple>/taim`。

### 整体结构

桌面端的界面、终端会话和 SSH 在同一个 Rust 进程中运行，可选的远程代理和平台辅助程序则单独运行。终端模拟器处理来自本地 PTY 或 SSH 通道的输出，再由 GPUI 绘制。浏览器端复用同一个模拟器、画布和工作区外壳，通信由浏览器宿主负责。

`NodeRouter` 从基于 DashMap 的连接池 `SshConnectionRegistry` 中分配连接，所以终端窗格、SFTP、端口转发和编辑器会共用每台服务器的一条 SSH 连接，除非某个终端设置为使用独立连接。每条连接都会经历 `connecting → active → idle → link_down → reconnecting` 这些状态。跳板机出现故障时，它后面的服务器会进入 `link_down`。每条转发规则都有自己的监听器。重连后，SFTP 会话会在新连接上重新获取，而在旧连接上发起的操作绝不会被悄悄转移到新连接。

```text
crates/
├── oxideterm-gpui-app/        # Desktop windows and runtime integration
├── oxideterm-gpui-web/        # Browser workspace and transports
├── oxideterm-gpui-shell/      # Shared workspace frame, tabs and pane layout
├── oxideterm-gpui-terminal/   # Desktop terminal panes and session integration
├── oxideterm-gpui-terminal-view/ # Shared canvas, input and standalone TerminalView
├── oxideterm-terminal-emulator/  # Grid, escape-sequence parsing and snapshots
├── oxideterm-terminal/        # Native sessions and transport I/O
├── oxideterm-ssh/             # SSH connections, NodeRouter, jump hosts
├── oxideterm-sftp/            # SFTP sessions and transfers
├── oxideterm-forwarding/      # Port forwarding runtime
├── oxideterm-gpui-ide/        # Remote IDE
├── oxideterm-ai/              # Taim Copilot: providers, MCP, RAG
├── oxideterm-cli/             # The taim command
├── oxideterm-i18n/            # Locale catalogs for the 11 interface languages
└── gpui-pre/                   # Patched copy of GPUI
```

继续阅读：[开发指南](../../docs/development/README.md)、[crate 地图](../../docs/development/crate-map.md)和[架构概览](../../docs/user-guide/zh-Hans/architecture.md)。

---

使用 Nix 时，可以执行 `nix build .#taim`、`nix run .` 或 `nix develop`。

---

## CLI

无界面的 `taim` CLI 无需启动桌面应用，适合自动化、CI 与诊断。

```sh
cargo run -p oxideterm-cli -- doctor --strict
cargo run -p oxideterm-cli -- settings validate --strict --json
cargo run -p oxideterm-cli -- connections search prod
cargo run -p oxideterm-cli -- forwards list --format json
cargo run -p oxideterm-cli -- cloud-sync push --dry-run --json
cargo run -p oxideterm-cli -- oxide export ./profile.taim --connection prod --password-stdin
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
cargo run -p oxideterm-cli -- completion install zsh --force
cargo run -p oxideterm-cli -- --config-dir ./fixture-config doctor --strict
```

### 命令行工具

在 **设置 → 常规 → CLI 伴侣工具** 中安装 `taim` 命令。它和应用共用同一份配置，不打开窗口也能检查、编写脚本和备份你的配置，还能从任意 Shell 打开新的标签页。会修改内容的命令可以先用 `--dry-run` 查看计划，加上 `--yes` 才会真正执行，并保留可回滚的备份。

```bash
taim terminal --cwd ~/project
taim doctor --strict
taim connections search prod
taim forwards list --format json
taim oxide export ./profile.taim --connection prod --password-stdin
```

提供 Bash、Zsh、Fish、PowerShell 和 Elvish 的 Shell 补全。全部命令见 [CLI 指南](../../docs/user-guide/zh-Hans/cli.md)。

---

<a id="install"></a>

---

## 技术栈

| 层级 | 技术 | 说明 |
|---|---|---|
| 界面框架 | GPUI（Zed） | GPU 加速的即时模式界面，纯 Rust 实现 |
| 运行时 | Tokio + DashMap | 异步运行时与并发映射 |
| SSH | russh（`ring`） | SSH 栈不依赖 OpenSSL/libssh2，支持 SSH Agent |
| 终端 | portable-pty + alacritty_terminal | 本地伪终端、终端模拟与 Sixel/Kitty 图形 |
| 插件 | Wasmtime/WASI 与进程路径 | manifest-only、受控 WASM 宿主调用，以及需要明确授权的本地进程 |
| AI 与检索 | SSE + BM25 + HNSW | 提供商流式传输、CJK 双字词与 RRF 融合 |
| 编辑器 | tree-sitter（语法）、自定义缓冲区 | 多语言，基于 SFTP |
| 加密 | ChaCha20-Poly1305 + Argon2id | AEAD + 内存困难型 KDF（256 MB） |
| 国际化 | oxideterm-i18n | 内置加载器，内置 11 种界面语言 |

---

## 安全

| 关注点 | 实现 |
|---|---|
| 已存储凭证 | macOS 钥匙串 / Windows Credential Manager / libsecret |
| 内存中的秘密 | 持有秘密的类型和临时缓冲区在支持的所有权边界使用 `zeroize` / `Zeroizing` |
| 诊断 | 支持报告优先输出结构化元数据和脱敏提示，避免携带秘密的原始负载 |
| AI 上下文 | 发往提供商的消息会过滤凭证模式；工作区上下文与操作仍由用户控制 |
| `.taim` | ChaCha20-Poly1305 + Argon2id |
| CLI 写操作 | dry-run 计划、`--yes` 保护和回滚备份 |
| 主机密钥 | 使用 `~/.ssh/known_hosts` 的 TOFU，拒绝意外变更 |
| 插件 | manifest-only、受控 WASM 宿主 API 或需要明确授权的本地进程 |

## 隐私与安全

- 保存的密码和密钥存放在系统钥匙串中（macOS 钥匙串、Windows 凭据管理器，或 Linux 上的 libsecret）。AI 服务商的密钥不会写入应用日志。
- 内存中的机密数据在释放时会被清零（zeroize）。
- 主机密钥在首次连接时信任，之后都与 `~/.ssh/known_hosts` 核对；密钥发生变化时会拒绝连接。
- 发送给 AI 服务商的文本会先经过凭据脱敏。
- 会话录制默认关闭。录制内容加密保存在你的设备上，不参与云同步，也不会记录你的键盘输入。
- 通知与审计默认关闭。开启后，数据保存在你的设备上，敏感细节会加密，且只记录 Taim 内部发生的操作。
- `.taim` 便携包使用 ChaCha20-Poly1305 加密，密钥由 Argon2id 派生（256 MB 内存，4 次迭代）。

---

<a id="build-from-source"></a>

---

## 合法使用提醒

Taim 按 GPL-3.0-only 许可发布，不附加额外的许可证限制。使用时，请仅访问你拥有或已获得明确授权的系统、网络和设备，并遵守适用法律。请勿使用 Taim 实施未经授权的访问、服务干扰或访问控制规避。

---

## 贡献

欢迎贡献代码、文档、翻译、插件、测试与问题复现。较大的改动或范围明确的修复请先通过 Issue 讨论。

```sh
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
```


---

## 支持与维护

带有可复现步骤和脱敏诊断信息的 bug 报告与回归问题会优先处理。功能请求会根据范围、安全性以及是否符合 Taim 的远程服务器工作区方向来评估。

<p align="center">
  <a href="https://github.com/AnalyseDeCircuit/oxideterm/stargazers">
    <img src="https://img.shields.io/github/stars/AnalyseDeCircuit/oxideterm?style=social" alt="GitHub stars">
  </a>
</p>

如果 Taim 帮助了你的工作流，GitHub Star、问题复现、翻译修正或插件都能让项目更容易继续推进。


---

## 链接

- [LINUX DO](https://linux.do/)


---

## 许可证

**GPL-3.0-only**。详细的第三方声明见 [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md)，其他通知见 [`NOTICE`](../../NOTICE)。

---

## 致谢

感谢 `russh`、`GPUI`、`alacritty_terminal`、`portable-pty`、`wasmtime` 和 `tree-sitter`。
