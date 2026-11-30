<p align="center">
  <img src="docs/media/taim-native-hero.png" alt="Taim — Your servers. One workspace." width="920">
</p>

[![Downloads](https://img.shields.io/github/downloads/AnalyseDeCircuit/oxideterm/total)](https://github.com/AnalyseDeCircuit/oxideterm/releases)

[**Download**](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest) ·
[**Documentation**](https://oxideterm.app) ·
[**Changelog**](.github/release-notes/stable-changelog.md) ·
[**Report an issue**](https://github.com/AnalyseDeCircuit/oxideterm/issues) ·
[**WeChat community**](https://github.com/AnalyseDeCircuit/oxideterm/issues/752) ·
[**LINUX DO community**](https://linux.do/)

> **Note — Taim is a fork.** This project is distributed by **Lytton** (China) as an independent product named **Taim**. It is derived from the upstream open-source project **OxideTerm** (original author **AnalyseDeCircuit**), licensed under **GPL-3.0-only**. The GPL-3.0 license text continues to govern every copy of this distribution. See [`LEGAL.md`](LEGAL.md) for the user-facing legal notice and see [`FORK.md`](FORK.md) for the project-level fork manifest covering upstream attribution, downstream redistribution obligations, trademarks, and issue triage. The upstream repository is at <https://github.com/AnalyseDeCircuit/OxideTerm>; Taim source is published at <https://gitee.com/lyttonlee/taim-app>.

---

## What Taim Is

Taim is an open-source, local-first workspace for connecting to servers and working across terminals, files, forwarding, host tools, and remote desktops.

**What you can do:**

- Manage SSH, Mosh, Telnet, Serial, RDP/VNC, SFTP, port forwards, local shells, and lightweight editing in one native workspace
- Keep remote work alive through network hiccups with Grace Period reconnect
- Ask Taim Sens AI to inspect live sessions and perform approved workspace actions through your own AI provider
- Load bounded Agent Skills and use the advanced terminal command sender for scheduled, repeatable, multi-target input

Your connections and operational data stay under your control. Taim requires no account, uses your own AI provider when Taim Sens is enabled, and keeps the desktop experience free of Electron and bundled browser runtimes.

---

<details>
<summary><b>Memory compared with Taim 1.x</b></summary>

Idle memory before and after the move from Tauri (1.x) to native GPUI (2.0). The 1.x figures include its WebView processes.

| Platform | 1.x (Tauri) | 2.0 (native) | Reduction |
|---|---:|---:|---:|
| macOS | 318.7 MB | 81.3 MB | 74% |
| Windows | 182.4 MB | 23.5 MB | 87% |

![Idle memory of Taim 1.x and 2.0 in the system process monitors](docs/screenshots/oxideterm-memory-comparison.png)

</details>

---

## Why Taim?

| If you care about... | Taim gives you... |
|---|---|
| One remote node, many tools | Terminal, SFTP, port forwarding, RDP/VNC, trzsz, native IDE, monitoring, and Taim Sens AI stay attached to the same workspace |
| A desktop app without Electron or a bundled WebView | GPUI draws the interface directly on a GPU surface, without shipping a browser runtime |
| Local-first operations workflows | SSH, Telnet, SFTP, forwarding, RDP/VNC, local shell, serial terminals, and config work without signup |
| BYOK Taim Sens AI instead of platform credits | Taim Sens uses your OpenAI/Anthropic/Gemini/Ollama/OpenAI-compatible endpoint with MCP, RAG, provider-aware reasoning controls, and approved workspace actions |
| Reconnect stability | Grace Period probes the old connection for 30s before replacing it, so TUI apps can survive short network drops |
| Pure-Rust SSH and credential safety | The SSH stack uses `russh` + `ring` without OpenSSL/libssh2; stored credentials use the OS keychain, and `.taim` bundles use ChaCha20-Poly1305 + Argon2id |


---

## Screenshots

The screenshots below show the Taim workspace across terminal, file, editing, and forwarding workflows.

The screenshots use demo connections, listening ports, files, and editor contents.

### Welcome

Resume a saved connection, open a local terminal, or import connections from the welcome screen.

![Taim welcome screen with saved connections and quick actions](docs/screenshots/welcome.png)

### Mixed workspace

An SSH terminal, a local terminal, Markdown notes and SFTP together in one tab. Mix pages from different servers and your own machine in up to 16 panes.

![Four-pane workspace combining SSH, a local terminal, notes and SFTP](docs/screenshots/mixed-workspace.png)

### Session manager

Organize saved connections in groups and import them from SSH configuration or other clients.

![Session manager with grouped demo connections](docs/screenshots/session-manager.png)

### Terminal

An SSH session. The sidebar lists what you can open on this server: more terminals, SFTP, the IDE and port forwarding.

![SSH terminal with colorized output and connection actions in the sidebar](docs/screenshots/terminal/SSHTERMINAL.png)

### Files

Local and remote folders side by side, with the transfer queue below.

![Dual-pane SFTP file manager with a transfer queue](docs/screenshots/sftp/sftp.png)

### IDE

Open a remote project and edit its files in tabs.

![Remote project open in the built-in IDE](docs/screenshots/miniIDE/miniide.png)

### Port forwarding

Taim lists the ports listening on the server. Forward any of them with one click, or use a quick forward for tools like Jupyter.

![Port forwarding page with quick presets and a list of remote listening ports](docs/screenshots/PORTFORWARD/PORTFORWARD.png)

### Remote desktop

Open an RDP desktop in a workspace tab, with display sizing and reconnect controls below.

![RDP desktop inside a Taim workspace](docs/screenshots/rdp-desktop.png)

### Plugin manager

Manage installed plugins and browse the marketplace.

![Plugin manager showing installed plugins and category filters](docs/screenshots/plugin-manager.png)

### Cloud sync

Check the status and history of encrypted, self-hosted sync.

![Taim Cloud Sync overview with demo version details and recent activity](docs/screenshots/cloud-sync.png)

<details>
<summary><b>Watch how to edit a file in a Docker container</b></summary>

![Editing and saving a file inside a Docker container in Taim](docs/media/container-file-edit.gif)

</details>


---

## Built for Remote Operations

Taim keeps terminal rendering, connection state, reconnect orchestration, files, forwarding, automation, and AI context inside one Rust application. The result is a workspace in which tools share the same server identity and session lifecycle instead of behaving like disconnected utilities.

| Aspect | Bundled browser approach | Taim |
|---|---|---|
| **Rendering** | Browser engine and web layout | GPUI on a GPU surface |
| **Terminal data flow** | WebSocket → JS event loop → xterm.js | Rust input → `TerminalState` mutation → GPUI render |
| **Connection lifecycle** | Split across frontend and backend layers | One in-process connection and reconnect pipeline |
| **AI context** | Copied through an application bridge | Built from the active workspace with user approval |
| **Plugin runtime** | Browser scripting environment | Manifest-only, capability-scoped WASM, and trusted process runtimes |
| **CLI** | Requires the desktop app running | Standalone binary, direct crate linkage |
| **Runtime boundary** | Desktop wrapper plus browser runtime | Native process with no bundled browser runtime |


---

## Feature Overview

| Category | Features |
|---|---|
| **Session Manager & Imports** | Search, sort, group and nest saved connections with tags, colors, icons and notes; import from `~/.ssh/config` (including `Match`, `ProxyJump` and `RemoteCommand`) or from SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell and XTerminal with a preview before saving; imported hosts stay in sync with the config file, and saved connections can be exported again |
| **Portable & Install Channels** | Windows x64/ARM64 installers plus portable `.zip` archives, macOS DMG and app archives, Linux AppImage, `.deb` and `.rpm`; release assets carry signatures and a `sha256sums.txt` for verification, and Nix builds are available as `nix build .#taim` |
| **Command Bar & Completion** | Bottom command bar with multi-line input, history, built-in and custom command completions, Quick Commands with pinned groups, and command folding that keeps the exit status |
| **Terminal & Connections** | Local shells, SSH, Mosh, Telnet, serial, split panes, Free Type Mode, shell integration, command marks, configurable session logs, recording, trzsz transfers, terminal graphics, native tmux -CC control mode with pane layouts and draggable dividers, named broadcast groups, advanced multi-target command sending, multi-hop routes, host-key verification, Agent forwarding, 2FA, and Grace Period reconnect |
| **Files & Remote Editing** | SFTP browsing, transfer queues, speed limits, progress and ETA, bookmarks, safe writes, local file management, remote project trees, multi-tab editing, conflict handling, and workspace restore |
| **Forwarding & Networking** | Local, remote, and dynamic SOCKS5 forwarding, saved rules, reconnect-aware restore, remote port detection, connection topology, and ad-hoc socket debugging |
| **Host Operations & Remote Desktop** | Host monitoring, processes, services, logs, ports, tasks, disks, packages, containers, tmux, built-in RDP and VNC, clipboard, input, reconnect, and viewport-aware sizing |
| **Taim Sens & Automation** | BYOK providers, MCP, local RAG, Agent Skills, approved workspace actions, command policy, chat history, encrypted cloud sync, portable `.taim` bundles, and a standalone CLI for automation and diagnostics |
| **Extensions & Personalization** | Manifest-only, capability-scoped WASM, and process plugins, custom tabs and settings, Quick Commands, themes, background images, configurable shortcuts, and 11 interface languages |

---

## Feature Details

Items marked *(plugin)* are installed from the Plugin Marketplace inside the app.

### Workspace

- Session Manager for searching, sorting, grouping, importing and exporting saved connections, with nested groups, tags, colors, icons and notes
- Import from `~/.ssh/config`, including `Match` blocks, `ProxyJump` chains and `RemoteCommand`, with imported hosts kept up to date
- Import from SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell and XTerminal (SSH), with a preview before saving
- Tab scopes that show all tabs, global pages, local terminals or a single server, while hidden sessions keep running
- Up to 16 panes in one tab, mixing terminals, SFTP, the IDE, forwards, notes, settings and remote desktops
- Detached windows: move a tab into its own window and back without dropping its sessions
- Tile 2–16 open terminals into one grid without reconnecting them
- Command palette for actions and saved connections, and Zen mode for focusing on one page
- Saved local terminal profiles with their own shell, starting directory and icon
- Workspace, window size, full-screen state and display placement restored at launch

### Terminal

- Local shells detected automatically: Unix shells, Command Prompt, Windows PowerShell, PowerShell Core, Git Bash and Nushell
- Split panes with draggable dividers, where a new local split opens in the same working directory
- Search with regular expressions, case matching and multi-line queries, kept separately in every pane
- Shell integration for Bash, Zsh, Fish, Nushell and PowerShell that tracks working directories, exit codes and command marks, and installs on remote servers from the app
- Command folding that collapses finished output and keeps its exit status
- Bottom command bar with multi-line input, history, built-in and custom command completions, and Quick Commands
- Fuzzy history suggestions, plus optional per-connection history that survives restarts
- Free Type Mode for editing the current command with the mouse
- Edit multi-line pastes before they're sent, with undo and code-fence removal
- Triggers that watch output for text or regex matches, then send input, run a Quick Command, launch a program or turn the match into a clickable action
- Semantic coloring for unstyled output such as errors, Git states, permissions, addresses and dates, plus keyword and regex highlights
- Clickable URLs and file paths, per-line timestamps with millisecond precision, and unread-output markers on tabs
- Sixel and Kitty graphics, including Kitty animations
- Native `tmux -CC` control mode with pane layouts and draggable dividers
- Sync groups that send your typing to several terminals, and a command sender for text or hex with pacing, intervals and repeats
- Quick Commands with groups, pinning, text, choice or secret parameters, and rules for which hosts they appear on
- Session logs with filename templates, size and retention limits and optional ANSI codes, plus `.cast` recordings with a built-in player
- Copy, cut and paste that act on Vim, Neovim or Emacs selections, locally and in supported SSH sessions
- Per-connection Backspace and Delete sequences and text encodings

### Connections

- SSH sign-in with passwords, private keys, OpenSSH certificates, managed keys, an SSH agent, keyboard-interactive prompts or Kerberos
- SSH agent discovery or a custom agent endpoint (`SSH_AUTH_SOCK` on macOS and Linux, `\\.\pipe\openssh-ssh-agent` on Windows), and agent forwarding
- Ed25519, RSA and ECDSA keys, ChaCha20-Poly1305 and AES-GCM ciphers, adjustable algorithm order, and a compatibility option for legacy servers
- TOTP codes generated and filled in when a matching verification prompt appears, on the server or on any jump host
- FIDO security keys (`ed25519-sk`, `ecdsa-sk`) with PIN and touch prompts *(plugin)*
- Jump-host chains with separate sign-in for each hop, HTTP CONNECT and SOCKS5 upstream proxies, and ProxyCommand
- Grace Period reconnect, which restores your forwards, resumes transfers and reopens editor files on the new connection
- One shared connection per server, or separate authentication for each new terminal
- X11 forwarding, trusted or untrusted
- Temporary connections without saving, and `ssh://`, `telnet://`, `mosh://`, `rdp://` and `vnc://` links that open in the app
- Mosh with adaptive local echo prediction *(plugin)*
- Telnet with option negotiation, proxy routing and configurable line endings
- Serial ports with baud rate, data bits, parity, stop bits and flow control, hex input and output, and Break, DTR and RTS controls
- Bluetooth LE terminals over Nordic UART Service or custom GATT characteristics

### Files and transfers

- Dual-pane local and remote file manager with favorites, path completion, and list or tree views
- Paired local and remote bookmarks, saved per connection
- Transfer queue with parallel transfers, speed limits, ETA, pause, resume and retry, and interrupted SFTP transfers that come back paused after a restart
- Overwrite, skip or rename on conflicts, for one file or all of them
- SFTP with automatic SCP fallback for hosts without an SFTP subsystem
- Standalone SFTP connections, and server-to-server transfers relayed through the app
- FTP and explicit FTPS
- Drop files on an SSH terminal to upload them to its current directory
- `trz`/`tsz` (trzsz) and `rz`/`sz` (ZMODEM) from the remote shell, and XMODEM, YMODEM and ZMODEM on serial connections
- Previews for text, code, Markdown, images, audio, video, hex and fonts
- PDF, SQLite, certificate and binary viewers *(plugin)*
- Jump from a terminal to the same directory in SFTP, and send an SFTP directory back to the terminal

### Editor and IDE

- Remote IDE over SFTP, plain shell commands, or a remote agent that adds symbol indexing, completion and file watching
- Convert an idle terminal into an IDE with the same user, container and directory
- Tabs, a project tree with multi-select, project search, and find and replace with regex and capture groups
- Files up to 100 MiB, with encoding, BOM and line endings preserved
- Safe saves with conflict handling, and optional autosave when you switch tabs
- Open files and unsaved edits restored after a restart
- Git views for branches, worktrees, staging, history, ahead/behind counts and merge or rebase states
- Project task detection and execution
- Syntax highlighting for 15 languages built in, and over 20 more as plugins *(plugin)*
- Markdown preview with tables, formulas and footnotes

### Port forwarding and networking

- Local, remote and dynamic (SOCKS5) forwarding with saved rules that can start with the connection
- Ports listening on the server detected and forwarded in one click
- Standalone SSH tunnels that run without a terminal, optionally from app startup
- Forwards restored after a reconnect, while rules you stopped stay stopped
- App-wide proxy settings, and the system's trusted certificates (including corporate CAs) for the app's network requests
- Connection topology view and ad-hoc socket debugging

### Remote desktop

- RDP and VNC with keyboard, mouse, clipboard, scaling and reconnect *(plugin)*
- RDP across several monitors, with network-quality profiles *(plugin)*
- VNC over VeNCrypt TLS *(plugin)*
- RDP and VNC through SSH jump hosts *(plugin)*
- WSLg apps in a built-in viewer (Windows)

### Host Tools

- Works on the local machine and on any SSH server
- CPU, memory, swap, disks, network, load and latency, with trend charts
- Processes (signals, stop and continue, nice), services (systemd, launchd, BSD and Windows), scheduled tasks and packages, including winget upgrades and uninstalls on Windows
- Logs with presets and follow mode, listening ports with exposure hints, and filesystems with low-space warnings
- Docker containers: status, ports, start, stop, restart and logs
- GPU and NPU monitoring for NVIDIA, AMD ROCm, Hygon DCU, Huawei Ascend, Intel XPU, Moore Threads MUSA and Cambricon
- tmux, Zellij and Herdr sessions: attach, create, split and rename
- Connection pool and connection matrix dashboards, and SSH latency in the terminal toolbar

### Taim Sens AI

- OpenAI (including the Responses API), Anthropic, Gemini, DeepSeek, xAI Grok, Xiaomi MiMo, Ollama or any OpenAI-compatible endpoint, with thinking-effort controls
- Context from the terminals, files and settings you select, and tools that run commands, drive interactive programs, edit files and transfer data
- Read-only, default or approval-free modes, per-category tool permissions, command policy rules, and extra review for destructive or credential-related commands
- Image attachments, conversation branches, message editing and queued follow-ups
- Subagents that work in parallel, background tasks, and tasks that resume after an interruption
- Codex and Claude Code through ACP, plus launchers for OpenCode, Antigravity, Cursor, Grok Build, GitHub Copilot CLI, Qwen Code and Kimi CLI *(plugin)*
- MCP servers over stdio, Streamable HTTP or legacy SSE
- External MCP Control, which lets editors and other AI tools use your saved connections through Taim, with permissions you grant per tool group and can revoke
- [Agent Skills](docs/agent-skills.md) (`SKILL.md`) with `/skill-name` completion
- A knowledge base of Markdown notes with BM25 keyword and HNSW vector search, CJK tokenization, and Mermaid diagrams in previews

### Security

- App Lock with Touch ID (macOS) or Windows Hello (Windows), while connections keep running
- Saved sudo and su passwords offered at the prompt, scoped to the local machine, one connection or a host pattern, with optional TOTP for two-step prompts
- Operation audit with filters, retention limits, and JSON or CSV export
- Encrypted session recordings with playback, seeking and speed control
- A permission review before any plugin is activated

### Sync and backup

- Cloud Sync over WebDAV, S3-compatible storage (including Alibaba Cloud OSS), a Git repository, GitHub Gist, Dropbox, OneDrive, Google Drive or HTTP JSON
- Pick what syncs, merge changes made on several devices, and resolve each conflict yourself
- Rollback backups, and recovery from an interrupted sync
- Encrypted `.taim` bundles for connections, forwards, settings, Quick Commands and keys, with skip, rename, replace or merge on import
- Portable mode that runs from a folder with its own encrypted keystore
- In-app updates on the Stable or Beta channel

### Personalization

- Light, dark or system appearance with separate app and terminal themes, and a theme editor
- Background images, animations and videos, with generated effects such as fog, particles, meteors and water caustics, plus extra media packs *(plugin)*
- Window opacity and corner styles
- Font stacks with separate CJK fonts, ligatures and weights, and separate editor typography
- Interface scaling, cursor style, padding and motion settings
- Custom keyboard shortcuts, and searchable settings you can rearrange
- 11 interface languages, IME input and bidirectional text

### Plugins

| Type | How it runs | What it can reach |
|---|---|---|
| **Manifest** | Declarative extension | Nothing; no code runs |
| **WASM** | Wasmtime/WASI or a sidecar process | Only the host capabilities it is granted |
| **Process** | An ordinary local process | Anything a local program can; the OS does not sandbox it |

Install process plugins only from sources you trust. Plugins made for Taim 1.x may still appear in the list, but 2.x doesn't run them.

---

<div align="center">

<a href="docs/media/ai-terminal-demo.mp4">
  <img src="docs/media/ai-terminal-demo.gif" alt="Taim Sens opening a terminal inside Taim" width="920">
</a>

*Watch Taim Sens follow a user request and open a terminal inside Taim.*

</div>

---

## Install

[Download the latest release](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest)

| OS | x64 | ARM64 |
|---|---|---|
| **macOS** | DMG (Intel) | DMG (Apple Silicon) |
| **Windows** | Installer (`.exe`) · Portable (`.zip`) | Installer (`.exe`) · Portable (`.zip`) |
| **Linux** | AppImage · `.deb` · `.rpm` | AppImage · `.deb` · `.rpm` |

The release page also has portable archives, signatures and a `sha256sums.txt` file for checking your download.

### macOS

If you install from the DMG manually and Gatekeeper blocks the app, remove the quarantine flag:

```bash
xattr -cr /Applications/Taim.app
```

### Windows

If you run the `.exe` installer manually and SmartScreen shows a warning, choose **More info → Run anyway**.

### Linux

```bash
# AppImage
chmod +x Taim_*_linux_*.AppImage && ./Taim_*_linux_*.AppImage

# Debian / Ubuntu
sudo dpkg -i Taim_*_linux_*.deb && sudo apt-get install -f

# Fedora / RHEL-compatible
sudo dnf install ./Taim_*_linux_*.rpm

```

### If the window doesn't draw

Set `TAIM_RENDER_PROFILE=compatibility` in the environment and start Taim again.

### First steps

1. Open the **Session Manager** and add a server, or import hosts from `~/.ssh/config`.
2. Connect to open a terminal.
3. From the same server, open SFTP, port forwarding or the IDE.
4. To use Taim Sens, add an AI provider in **Settings**.

---

Need to build from source? Continue to [Run From Source](#run-from-source).

---

## Under the Hood

Taim keeps terminal, SSH, Telnet, RDP, VNC, SFTP, forwarding, editing, AI, plugins, and CLI in one Rust architecture. The implementation notes below are for readers who want the engineering details.

<details>
<summary><strong>Architecture, SSH internals, GPUI shell, reconnect, AI, plugins, and more</strong></summary>
<br>

### Architecture — In-Process Core, No WebView Bridge

GPUI and the terminal/SSH backend share one Rust process; optional remote agents and platform helpers remain outside this boundary:

```
┌─────────────────────────────────────────────────┐
│               GPUI Render Loop                  │
│   WorkspaceApp  ·  Tab surfaces  ·  GPUI views  │
└──────────────────────┬──────────────────────────┘
                       │  in-process Arc<> / async
┌──────────────────────▼──────────────────────────┐
│             Domain Crates (Rust async)           │
│  NodeRouter → SshConnectionRegistry             │
│  TerminalState ← SSH PTY channel (russh)        │
│  SftpSession · ForwardingRuntime · IdeWorkspace │
│  Ai/ACP Entities · CloudSync · Plugin Runtimes  │
└─────────────────────────────────────────────────┘
```

There is no serialization boundary between the UI and the SSH/terminal backend. Terminal bytes mutate `TerminalState` directly — no JSON, no WebSocket, no Base64, no xterm.js parse pass. GPUI reads the state and emits GPU draw calls.

### 🔩 Pure Rust SSH — russh (ring)

The desktop app links the `russh` stack directly:

- **No OpenSSL/libssh2 in the SSH stack** — SSH cryptography is provided through `ring`
- Full SSH2: key exchange, channels, SFTP subsystem, port forwarding
- ChaCha20-Poly1305 and AES-GCM, Ed25519/RSA/ECDSA keys
- SSH Agent: Unix (`SSH_AUTH_SOCK`) and Windows (`\\.\pipe\openssh-ssh-agent`)
- Custom `AgentSigner` for russh `Signer` trait compatibility across `.await` bounds
- Multi-hop proxy chains with per-hop independent auth

### 🔄 Smart Reconnect with Grace Period

Reconnect is coordinated by one Rust pipeline:

1. **Detect** SSH keepalive timeout (Rust async task, no JS timer throttling)
2. **Snapshot** terminal panes, SFTP transfers, forwards, IDE files — all in-process
3. **Grace Period** (30 s): probe old SSH connection via keepalive; TUI apps survive on network switch
4. New SSH connection → restore forwards → resume transfers → reopen IDE files

Pipeline: `queued → snapshot → grace-period → ssh-connect → await-terminal → restore-forwards → resume-transfers → restore-ide → verify → done`

### 🛡️ SSH Connection Pool

`SshConnectionRegistry` is backed by `DashMap`; the workspace uses it through `NodeRouter` and runtime entities:

- **Default shared connection**: terminal panes, SFTP, port forwards, and IDE can share one physical SSH connection
- **Optional dedicated terminal**: a terminal policy can create its own registry key and physical connection without changing the shared node connection
- **State machine per connection**: `connecting → active → idle → link_down → reconnecting`
- **Node-first addressing**: everything is resolved by `nodeId` → `connectionId` by `NodeRouter`
- **NodeRuntimeStore**: in-process node runtime and serializable topology snapshot; `WorkspaceApp` helpers persist the snapshot to `session_tree.json`, while live handles are rebuilt on startup
- **Cascade propagation**: jump host failure → downstream nodes automatically marked `link_down`

`ConnectionRegistry` owns physical connections, health state, consumers, and idle cleanup. `WorkspaceRuntimeEntity` schedules probes and reconnect jobs. AI and plugins use capability handles, host snapshots, or terminal hooks rather than registering as physical connection consumers.

### 🤖 Taim Sens AI

Taim Sens is BYOK-first, with context building performed in-process:

- **Providers**: OpenAI, Anthropic (Claude), Google Gemini, Ollama/any OpenAI-compatible endpoint
- **MCP**: stdio + SSE transports, full tool discovery and invocation
- **RAG**: BM25 full-text + HNSW vector index, Reciprocal Rank Fusion, CJK bigram tokenizer
- **Context boundary**: provider-bound messages pass through credential-pattern redaction, while the user controls which workspace context and actions are approved
- **API keys**: stored in the OS keychain and deliberately excluded from structured logs and desktop-core message payloads

### 🎨 GPUI Desktop Shell

The entire UI is written in Rust using GPUI (Zed's GPU-backed UI framework):

- **No CSS, no DOM, no JavaScript** in the rendering pipeline
- **Workspace tab types**: local terminal, SSH, Telnet, Serial, RDP, VNC, SFTP, IDE, port forwards, session manager, cloud sync, settings, plugins, topology, monitoring, file manager, graphics, and custom plugin tabs
- **Split pane system**: binary pane tree, draggable dividers, up to 4 panes per terminal tab
- **Command palette**, global key bindings, sidebar panels — all GPUI primitives
- **Immediate-mode rendering**: UI reflects Rust state changes without a serialization round-trip

### 🧱 Terminal State and Rendering

Terminal rendering is modeled as Rust state first, then drawn by GPUI:

- PTY output lands in `TerminalState`; scrollback, cursor, selection, marks, and search state stay in Rust
- Rendering policy can shift between Boost, Normal, and Idle without asking a browser event loop to cooperate
- Sixel and Kitty graphics are tracked as terminal-owned assets instead of DOM nodes or canvas overlays
- Split panes share the same workspace state model, so tab restore and reconnect can snapshot terminal topology together

### 🗂️ SFTP and IDE Workspace

Remote files are part of the same node workspace rather than a separate disconnected feature:

- SFTP sessions are resolved through `NodeRouter` and carry a connection generation; reconnect reacquires an eligible session, but an old-generation operation is never silently replaced by a new connection
- Transfer queues track direction, progress, retry state, and speed limits independently from the visible file panes
- IDE tabs keep dirty buffers, remote paths, conflict state, and restore metadata together
- Remote writes use staged/atomic behavior where the backend supports it, keeping partial writes out of normal edit flows

### 🧩 Plugins, CLI, and Diagnostics

Extension and support surfaces stay inside explicit Rust-owned boundaries:

- Plugins support manifest-only, WASM, and ordinary process paths. WASM uses Wasmtime/WASI or a sidecar with controlled host calls; process plugins are local processes without an OS sandbox. Legacy Tauri ESM plugins may be shown but are not executed by Native.
- The CLI links directly to domain crates for settings, connections, forwards, plugins, quick commands, secrets, portable bundles, diagnostics, reports, batch plans, backups, and cloud sync
- Diagnostics prefer counts, paths, feature flags, and redacted hints over raw secret-bearing payloads
- Mutating CLI flows use dry-run plans, `--yes` guards, and rollback backups where applicable

### 🔀 Port Forwarding — Lock-Free I/O

Forwarding is implemented as a standalone Rust crate:

- Local (-L), Remote (-R), Dynamic SOCKS5 (-D)
- Message-passing architecture: SSH Channel owned by single `ssh_io` task — no `Arc<Mutex<Channel>>`
- Auto-restore on reconnect, death reporting, idle timeout

### 📦 trzsz — In-Band File Transfer

The in-band protocol is integrated directly with native file dialogs:

- Upload/download through the existing terminal stream — no extra ports or agents
- Works through ProxyJump chains
- Native file pickers (no browser memory constraints)
- Bidirectional, directory support, configurable limits

### 🔐 .taim Encrypted Export

Portable exports use:

- **ChaCha20-Poly1305 AEAD** authenticated encryption
- **Argon2id KDF**: 256 MB memory cost, 4 iterations — GPU brute-force resistant
- Covers: connections, forwards, settings, quick commands, plugin settings, portable secrets

</details>


---

## Run From Source

**Requirements:** Rust toolchain (Edition 2024), desktop environment capable of running GPUI.

```sh
# Run the app
cargo run

# If the renderer fails on your machine, try the compatibility profile
TAIM_RENDER_PROFILE=compatibility cargo run
```

```sh
# Build the headless CLI companion
./scripts/build/build-cli.sh

# Build the optional Linux remote agent
./scripts/build/build-agent.sh
```

CLI artifacts land in `crates/oxideterm-gpui-app/resources/cli-bin/<target-triple>/taim`.

---

### How it fits together

On desktop, the UI, terminal sessions and SSH run in one Rust process; the optional remote agent and platform helpers run separately. PTY or SSH output passes through the terminal emulator to the shared GPUI canvas. The browser host reuses the emulator, canvas and workspace shell with its own transports.

`NodeRouter` hands out connections from `SshConnectionRegistry`, a DashMap-backed pool, so terminal panes, SFTP, forwards and the editor share one SSH connection per server unless a terminal is set to use its own. Each connection moves through `connecting → active → idle → link_down → reconnecting`. When a jump host fails, the servers behind it go to `link_down`. Each forwarding rule runs its own listener. After a reconnect, SFTP sessions are reacquired on the new connection, and an operation started on the old connection is never moved over silently.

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
├── oxideterm-ai/              # Taim Sens: providers, MCP, RAG
├── oxideterm-cli/             # The taim command
├── oxideterm-i18n/            # Locale catalogs for the 11 interface languages
└── gpui-pre/                   # Patched copy of GPUI
```

Read next: the [development guide](docs/development/README.md), the [crate map](docs/development/crate-map.md) and the [architecture overview](docs/user-guide/en/architecture.md).

---

With Nix, use `nix build .#taim`, `nix run .` or `nix develop`.

---

## CLI

The headless `taim` CLI works without launching the app — useful for automation, CI, and diagnostics.

```sh
cargo run -p oxideterm-cli -- doctor --strict
cargo run -p oxideterm-cli -- settings validate --strict --json
cargo run -p oxideterm-cli -- connections search prod
cargo run -p oxideterm-cli -- forwards list --format json
cargo run -p oxideterm-cli -- cloud-sync push --dry-run --json
cargo run -p oxideterm-cli -- oxide export ./profile.taim --connection prod --password-stdin
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
cargo run -p oxideterm-cli -- completion install zsh --force

# Path/profile isolation for CI or fixture testing
cargo run -p oxideterm-cli -- --config-dir ./fixture-config doctor --strict
```

---

### Command-line tool

Install the `taim` command from **Settings → General → CLI Companion**. It shares the app's configuration, so you can check, script and back up your setup without opening the window, or open a new tab from any shell. Commands that change something show a plan with `--dry-run`, apply only with `--yes`, and keep a rollback backup.

```bash
taim terminal --cwd ~/project
taim doctor --strict
taim connections search prod
taim forwards list --format json
taim oxide export ./profile.taim --connection prod --password-stdin
```

Shell completions are available for Bash, Zsh, Fish, PowerShell and Elvish. The [CLI guide](docs/user-guide/en/cli.md) lists every command.


---

## Tech Stack

| Layer | Technology | Notes |
|---|---|---|
| **UI framework** | GPUI (Zed) | GPU-backed immediate mode, pure Rust |
| **Runtime** | Tokio + DashMap | Full async, lock-free concurrent maps |
| **SSH** | russh (`ring`) | No OpenSSL/libssh2 in the SSH stack; SSH Agent |
| **Local PTY** | portable-pty | Feature-gated, ConPTY on Windows |
| **Terminal emulation** | alacritty_terminal | VT100–VT500, Sixel, Kitty graphics |
| **Editor** | tree-sitter (syntax), custom buffer | Multi-language, SFTP-backed |
| **Encryption** | ChaCha20-Poly1305 + Argon2id | AEAD + memory-hard KDF (256 MB) |
| **Plugin runtime** | Wasmtime/WASI, sidecar WASM, and process paths | Controlled WASM host calls; process plugins are local and not OS-sandboxed |
| **AI streaming** | SSE (OpenAI/Anthropic/Gemini) | In-process, no IPC boundary |
| **RAG** | BM25 + HNSW vector index | CJK bigram tokenizer, RRF fusion |
| **i18n** | oxideterm-i18n (custom) | Built-in loader, 11 shipped locales |


---

## Security

| Concern | Implementation |
|---|---|
| **Stored credentials** | OS keychain (macOS Keychain / Windows Credential Manager / libsecret) |
| **Secret memory** | Secret-bearing Rust types and temporary buffers use `zeroize` / `Zeroizing` at supported ownership boundaries |
| **Diagnostics** | Support output favors structured metadata and redacted hints over secret-bearing payloads |
| **AI context** | Provider-bound messages pass through credential-pattern redaction; workspace context and actions remain user-controlled |
| **`.taim` export** | ChaCha20-Poly1305 + Argon2id (256 MB memory, 4 iterations) |
| **CLI writes** | Dry-run plans, `--yes` guards, rollback backups for state-changing commands |
| **Host keys** | TOFU with `~/.ssh/known_hosts`, rejects unexpected changes |
| **Plugin boundary** | Manifest-only, controlled WASM host API, or trusted local process |

---

## Privacy and security

- Saved passwords and keys are stored in your system keychain (macOS Keychain, Windows Credential Manager or libsecret on Linux). AI provider keys are kept out of the app's logs.
- Secrets held in memory are zeroized when they're dropped.
- Host keys are trusted on first use and checked against `~/.ssh/known_hosts`. A changed key is rejected.
- Text sent to an AI provider passes through credential redaction first.
- Session recording is off by default. Recordings are encrypted on your device, left out of Cloud Sync, and don't capture what you type.
- Notifications & Audit is off by default. When you turn it on, its data stays on your device with sensitive details encrypted, and it covers only what happens inside Taim.
- `.taim` bundles are encrypted with ChaCha20-Poly1305, using a key derived with Argon2id (256 MB of memory, 4 iterations).


---

## Lawful Use Notice

Taim is licensed under GPL-3.0-only without additional license restrictions. When using it, access only systems, networks, and devices that you own or are explicitly authorized to access, and comply with applicable law. Do not use Taim for unauthorized access, service disruption, or bypassing access controls.


---

## Contributing

Contributions are welcome across Rust code, documentation, translations, plugins, testing, and issue reproduction. Open an issue to discuss larger changes or well-scoped fixes.

Bug reports are most useful with a redacted CLI bundle:

```sh
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
```


---

## Support and Maintenance

Reproducible bug reports and regressions with redacted diagnostics are prioritized. Feature requests are reviewed based on scope, safety, and alignment with Taim's remote-server workspace direction.

<p align="center">
  <a href="https://github.com/AnalyseDeCircuit/oxideterm/stargazers">
    <img src="https://img.shields.io/github/stars/AnalyseDeCircuit/oxideterm?style=social" alt="GitHub stars">
  </a>
</p>

If Taim helps your workflow, a GitHub star, issue reproduction, translation fix, or plugin all make the project easier to keep moving.


---

## Links

- [LINUX DO](https://linux.do/)


---

## License

**GPL-3.0-only**. Detailed dependency attribution is recorded in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md), with additional notices in [`NOTICE`](NOTICE).


---

## Acknowledgments

[russh](https://github.com/warp-tech/russh) · [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) · [alacritty_terminal](https://github.com/alacritty/alacritty) · [portable-pty](https://github.com/wez/wezterm/tree/main/pty) · [wasmtime](https://wasmtime.dev/) · [tree-sitter](https://tree-sitter.github.io/)
