<h1 align="center">⚡ Taim</h1>

<p align="center">
  <strong>面向遠端伺服器、具備 AI 能力的原生維運工作區 —— 純 Rust 原生應用</strong>
  <br>
  SSH、Mosh、Telnet、序列埠、RDP/VNC、SFTP、連接埠轉發 和輕量編輯，集中在一個原生工作區。
  <br>
  GPU 直接渲染。免費，無需註冊。
  <br>
  <strong>不使用 Electron。 不捆綁 WebView。不蒐集遙測。無需訂閱。BYOK 優先。純 Rust SSH，不依賴 OpenSSL/libssh2。</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-2.0.30-blue" alt="版本">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="平台">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="授權">
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange" alt="Rust 2024">
  <img src="https://img.shields.io/badge/ui-GPUI-green" alt="GPUI">
</p>

<p align="center">
  <sub>開源、本機優先，使用 GPUI 進行 GPU 繪製。</sub>
</p>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.zh-Hans.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.es.md">Español</a> | <a href="README.it.md">Italiano</a> | <a href="README.pt-BR.md">Português</a> | <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <img src="../../docs/media/taim-native-hero.png" alt="Taim 功能概覽" width="920">
</p>

[![下載量](https://img.shields.io/github/downloads/AnalyseDeCircuit/oxideterm/total)](https://github.com/AnalyseDeCircuit/oxideterm/releases)

[**下載**](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest) ·
[**文件**](https://oxideterm.app) ·
[**更新紀錄**](../../.github/release-notes/stable-changelog.md) ·
[**報告問題**](https://github.com/AnalyseDeCircuit/oxideterm/issues) ·
[**微信交流群**](https://github.com/AnalyseDeCircuit/oxideterm/issues/752) ·
[**LINUX DO 社群**](https://linux.do/)

> **Note — Taim is a fork.** This project is distributed by **Lytton** (China) as an independent product named **Taim**. It is derived from the upstream open-source project **OxideTerm** (original author **AnalyseDeCircuit**), licensed under **GPL-3.0-only**. The GPL-3.0 license text continues to govern every copy of this distribution. See [`LEGAL.md`](../../LEGAL.md) for the user-facing legal notice and see [`FORK.md`](../../FORK.md) for the project-level fork manifest covering upstream attribution, downstream redistribution obligations, trademarks, and issue triage. The upstream repository is at <https://github.com/AnalyseDeCircuit/OxideTerm>; Taim source is published at <https://gitee.com/lyttonlee/taim-app>.

---

## Taim 是什麼

Taim 是面向 SSH 與遠端維運的開源工作區。終端、檔案、連接埠轉發、主機工具和遠端桌面都集中在同一個工作區中。

**你可以做什麼：**

- 在同一個工作區中管理 SSH、Mosh、Telnet、序列埠、RDP/VNC、SFTP、連接埠轉發、本機 Shell 與輕量編輯
- 透過 Grace Period 重連機制，應對短暫網路中斷並維持遠端工作
- 使用你自己的 AI 服務商，讓 Taim Copilot 檢查作用中的工作階段並執行經過核准的工作區操作

連線資訊與維運資料始終由你掌控。Taim Copilot 使用你自己的 AI 服務商，無需註冊帳號。

---

<details>
<summary><b>與 Taim 1.x 的記憶體比較</b></summary>

從 Tauri（1.x）遷移到原生 GPUI（2.0）前後的閒置記憶體。1.x 的數值包含其 WebView 處理程序。

| 平台 | 1.x（Tauri） | 2.0（原生） | 降幅 |
|---|---:|---:|---:|
| macOS | 318.7 MB | 81.3 MB | 74% |
| Windows | 182.4 MB | 23.5 MB | 87% |

![系統處理程序監視器中 Taim 1.x 與 2.0 的閒置記憶體](../../docs/screenshots/oxideterm-memory-comparison.png)

</details>

---

## 為什麼選擇 Taim？

| 如果你在意…… | Taim 提供…… |
|---|---|
| 一個遠端節點，多種工具 | 終端、SFTP、連接埠轉發、RDP/VNC、trzsz、原生 IDE、監控和 Taim Copilot AI 都附屬於同一工作區 |
| 沒有 Electron 或捆綁 WebView 的桌面應用程式 | GPUI 直接在 GPU 表面繪製介面，無需附帶瀏覽器執行環境 |
| 本機優先的維運流程 | SSH、Telnet、SFTP、轉發、RDP/VNC、本機 Shell、序列埠終端和設定無需註冊即可使用 |
| 自帶金鑰的 Taim Copilot AI，而非平台額度 | Taim Copilot 使用你的 OpenAI、Anthropic、Gemini、Ollama 或 OpenAI 相容端點，並支援 MCP、本機 RAG、依服務商適配的推理控制和經核准的工作區操作 |
| 重連穩定性 | Grace Period 會在替換連線前探測舊連線 30 秒，讓 TUI 應用程式能穿越短暫的網路中斷 |
| 純 Rust SSH 與憑證安全 | SSH 堆疊透過 `russh` + `ring` 提供，不依賴 OpenSSL/libssh2；已儲存憑證使用系統鑰匙圈，`.taim` 套件使用 ChaCha20-Poly1305 + Argon2id |


---

## 截圖

以下截圖展示了 Taim 的終端、檔案、編輯與連接埠轉發工作流程。

截圖中的連線、監聽連接埠、檔案和編輯器內容均為示範資料。

### 首頁

從首頁重新開啟已儲存的連線、開啟本機終端機，或匯入連線。

![Taim 首頁，顯示已儲存的連線和快速操作](../../docs/screenshots/welcome.png)

### 混合工作區

將 SSH 終端機、本機終端機、Markdown 筆記和 SFTP 放進同一個分頁。本機與不同伺服器的頁面可以自由組合，最多支援 16 個窗格。

![組合 SSH、本機終端機、筆記和 SFTP 的四窗格工作區](../../docs/screenshots/mixed-workspace.png)

### 工作階段管理員

依群組整理已儲存的連線，也可以從 SSH 設定或其他用戶端匯入。

![依群組顯示示範連線的工作階段管理員](../../docs/screenshots/session-manager.png)

### 終端機

一個 SSH 工作階段。側邊欄列出了這台伺服器上可以開啟的內容：更多終端機、SFTP、IDE 和連接埠轉發。

![附彩色輸出的 SSH 終端機，側邊欄顯示連線操作](../../docs/screenshots/terminal/SSHTERMINAL.png)

### 檔案

本機和遠端資料夾左右並排，傳輸佇列在下方。

![附傳輸佇列的 SFTP 雙欄檔案管理器](../../docs/screenshots/sftp/sftp.png)

### IDE

開啟遠端專案，在分頁中編輯檔案。

![在內建 IDE 中開啟的遠端專案](../../docs/screenshots/miniIDE/miniide.png)

### 連接埠轉發

Taim 會列出伺服器上正在監聽的連接埠。點一下就能轉發其中任何一個，也可以用快速轉發開啟 Jupyter 這類常用工具。

![連接埠轉發頁面，顯示快速轉發選項和遠端監聽連接埠清單](../../docs/screenshots/PORTFORWARD/PORTFORWARD.png)

### 遠端桌面

在工作區分頁中開啟 RDP 桌面，下方可調整顯示大小或重新連線。

![在 Taim 工作區中開啟的 RDP 遠端桌面](../../docs/screenshots/rdp-desktop.png)

### 外掛管理器

管理已安裝的外掛，依類別瀏覽外掛市集。

![外掛管理器中的已安裝外掛清單和類別篩選](../../docs/screenshots/plugin-manager.png)

### 雲端同步

查看加密自託管同步的狀態和記錄。

![雲端同步概覽，顯示示範版本資訊和近期活動](../../docs/screenshots/cloud-sync.png)

<details>
<summary><b>觀看如何編輯 Docker 容器中的檔案</b></summary>

![在 Taim 中編輯並儲存 Docker 容器裡的檔案](../../docs/media/container-file-edit.gif)

</details>


---

## 為遠端維運而設計

Taim 將連線、檔案、轉發、主機工具、自動化與 AI 上下文放在同一個 Rust 工作區中。各項工具共享同一台伺服器的身分與工作階段生命週期。

| 面向 | 捆綁瀏覽器的方案 | Taim |
|---|---|---|
| **繪製** | 瀏覽器引擎與網頁版面 | GPU 表面上的 GPUI |
| **終端資料流** | WebSocket → JavaScript 事件迴圈 → xterm.js | Rust 輸入 → `TerminalState` 變更 → GPUI 繪製 |
| **連線生命週期** | 分散在前端與後端層 | 單一行程內連線與重連流程 |
| **AI 上下文** | 經由應用程式橋接複製 | 在使用者核准下從作用中的工作區建立 |
| **外掛執行階段** | 瀏覽器腳本環境 | 具能力範圍的 WASM 執行階段 |
| **CLI** | 需要桌面應用程式正在執行 | 獨立二進位檔，直接連結 crate |
| **執行階段邊界** | 桌面外殼加瀏覽器執行階段 | 不帶捆綁瀏覽器執行階段的原生行程 |


---

## 功能

| 類別 | 功能 |
|---|---|
| **工作階段管理員與匯入** | 搜尋、排序、分組並巢狀顯示已儲存的連線，支援標籤、顏色、圖示與備註；可從 `~/.ssh/config`（含 `Match`、`ProxyJump` 與 `RemoteCommand`）或從 SecureCRT、Xshell、Termius、MobaXterm、WindTerm、Electerm、FinalShell、XTerminal 匯入，儲存前可預覽；匯入的主機會隨設定檔保持更新，已儲存的連線也可以再次匯出 |
| **可攜版與安裝管道** | Windows 提供 x64/ARM64 安裝程式與可攜版 `.zip`，macOS 提供 DMG 與 app 壓縮檔，Linux 提供 AppImage、`.deb` 與 `.rpm`；發行資源附帶簽章與用來驗證的 `sha256sums.txt`，Nix 使用者可執行 `nix build .#taim` |
| **命令列與補全** | 底部命令列支援多行輸入、歷史記錄、內建及自訂命令補全、可置頂的快捷命令分組，以及保留結束狀態的命令摺疊 |
| **終端與連線** | 本機 Shell、SSH、Mosh、Telnet、序列埠、分割窗格、自由輸入模式、可設定的工作階段日誌、具窗格版面與可拖曳分隔線的原生 tmux -CC 控制模式、具名稱的廣播群組、高階多目標命令傳送、多跳路由與穩定重連 |
| **檔案與遠端編輯** | SFTP、傳輸佇列、收藏夾、安全寫入、專案樹與多分頁編輯 |
| **轉發與網路** | 本機、遠端與動態 SOCKS5 轉發、已儲存規則與 Socket 除錯 |
| **主機維運與遠端桌面** | 監控、行程、服務、日誌、連接埠、工作、磁碟、套件、容器、tmux、RDP 與 VNC |
| **Taim Copilot 與自動化** | 自有 AI 服務商、MCP、本機 RAG、Agent Skills、已核准操作、加密雲端同步與 CLI |
| **擴充與個人化** | manifest-only、WASM 與程序外掛、自訂分頁、快速命令、主題、背景圖片、快捷鍵與 11 種介面語言 |

---

## 功能明細

標有 *（外掛）* 的功能需要在應用程式內的外掛市集安裝。

### 工作區

- 工作階段管理器：搜尋、排序、分組、匯入和匯出已儲存的連線，支援巢狀群組、標籤、顏色、圖示和備註
- 從 `~/.ssh/config` 匯入，支援 `Match` 區塊、`ProxyJump` 鏈和 `RemoteCommand`，匯入的主機會隨設定檔保持更新
- 從 SecureCRT、Xshell、Termius、MobaXterm、WindTerm、Electerm、FinalShell 和 XTerminal（SSH）匯入，儲存前可預覽
- 分頁範圍：只顯示全部分頁、全域頁面、本機終端機或某一台伺服器，隱藏的工作階段照常執行
- 一個分頁最多容納 16 個窗格，終端機、SFTP、IDE、連接埠轉發、筆記、設定和遠端桌面可以混合排列
- 分離視窗：把分頁移到獨立視窗再移回來，工作階段不會中斷
- 把 2–16 個已開啟的終端機平鋪成網格，無需重新連線
- 命令面板可尋找操作和已儲存的連線；禪模式只保留目前頁面，方便專注
- 已儲存的本機終端機設定檔，各自帶有 Shell、起始目錄和圖示
- 啟動時還原工作區、視窗大小、全螢幕狀態和所在的顯示器

### 終端機

- 自動偵測本機 Shell：常見的 Unix Shell、命令提示字元、Windows PowerShell、PowerShell Core、Git Bash 和 Nushell
- 分割窗格附可拖曳的分隔線，新的本機分割窗格會沿用原窗格的工作目錄
- 搜尋支援正規表示式、大小寫比對和多行查詢，每個窗格各自保留搜尋狀態
- Shell 整合支援 Bash、Zsh、Fish、Nushell 和 PowerShell，記錄工作目錄、結束代碼和命令標記，並可從應用程式內安裝到遠端伺服器
- 命令摺疊：收合已執行完畢的命令輸出，同時保留其結束狀態
- 底部命令列支援多行輸入、歷史紀錄、內建及自訂命令補全和快捷命令
- 模糊比對的歷史建議，以及可選的依連線儲存、重新啟動後仍保留的歷史紀錄
- 自由輸入模式：用滑鼠編輯目前的命令
- 多行貼上在送出前可以先編輯，支援復原和移除程式碼圍欄
- 終端觸發器：輸出中比對到文字或正規表示式後，送出輸入、執行快捷命令、啟動程式，或把比對內容變成可點擊的操作
- 語義著色會為沒有顏色的輸出上色，例如錯誤、Git 狀態、權限、位址和日期；另有關鍵字與正規表示式醒目提示
- 可點擊的 URL 和檔案路徑、精確到毫秒的逐行時間戳記，以及分頁上的未讀輸出標記
- Sixel 和 Kitty 圖形，包括 Kitty 動畫
- 原生 `tmux -CC` 控制模式，支援窗格版面配置和可拖曳的分隔線
- 同步群組可以把你的輸入同時送到多個終端機；命令傳送器能依節奏、間隔和重複次數傳送文字或十六進位資料
- 快捷命令支援分組、釘選、文字/選項/保密參數，以及控制在哪些主機上顯示的規則
- 工作階段日誌支援檔名範本、大小和保留期限以及可選的 ANSI 控制碼；另有 `.cast` 錄製和內建播放器
- 複製、剪下和貼上可以直接作用於 Vim、Neovim 或 Emacs 中的選取範圍，本機和受支援的 SSH 工作階段都能使用
- 依連線設定 Backspace 和 Delete 鍵送出的序列以及文字編碼

### 連線

- SSH 登入方式：密碼、私密金鑰、OpenSSH 憑證、受管理的金鑰、SSH Agent、鍵盤互動式驗證或 Kerberos
- SSH Agent 支援自動探索或自訂端點（macOS 和 Linux 上為 `SSH_AUTH_SOCK`，Windows 上為 `\\.\pipe\openssh-ssh-agent`），也支援 Agent 轉發
- 支援 Ed25519、RSA 和 ECDSA 金鑰以及 ChaCha20-Poly1305 和 AES-GCM 加密演算法，可以調整演算法順序，並提供舊版伺服器相容選項
- 出現符合的驗證提示時，自動產生並填入 TOTP 驗證碼，伺服器和每台跳板主機都適用
- FIDO 安全金鑰（`ed25519-sk`、`ecdsa-sk`），附 PIN 和觸碰提示 *（外掛）*
- 多層跳板主機鏈路，每一跳各自驗證；支援 HTTP CONNECT 和 SOCKS5 上游代理伺服器以及 ProxyCommand
- 寬限期重新連線：在新連線上還原連接埠轉發、繼續傳輸並重新開啟編輯器中的檔案
- 每台伺服器共用一條連線，或讓每個新終端機各自驗證
- X11 轉發，可選信任或不信任模式
- 不儲存也能臨時連線；`ssh://`、`telnet://`、`mosh://`、`rdp://` 和 `vnc://` 連結可以直接在應用程式中開啟
- Mosh，支援自適應的本機回顯預測 *（外掛）*
- Telnet，支援選項協商、代理路由和可設定的換行字元
- 序列埠：可設定鮑率、資料位元、同位位元、停止位元和流量控制，支援十六進位收發以及 Break、DTR 和 RTS 控制
- 藍牙 BLE 終端機，透過 Nordic UART Service 或自訂 GATT 特徵值通訊

### 檔案與傳輸

- 本機與遠端雙欄檔案管理器，附我的最愛、路徑自動完成，以及清單或樹狀檢視
- 依連線儲存成對的本機與遠端路徑書籤
- 傳輸佇列支援平行傳輸、速度限制、剩餘時間、暫停、繼續和重試；中斷的 SFTP 傳輸在重新啟動後會以暫停狀態恢復
- 遇到衝突時可以選擇覆寫、略過或重新命名，既可只套用到一個檔案，也可套用到全部
- 主機缺少 SFTP 子系統時，SFTP 會自動改用 SCP
- 獨立的 SFTP 連線，以及經由應用程式中轉的伺服器間傳輸
- FTP 和明確式 FTPS
- 把檔案拖到 SSH 終端機上，即可上傳到該終端機的目前目錄
- 在遠端 Shell 中使用 `trz`/`tsz`（trzsz）和 `rz`/`sz`（ZMODEM）；序列埠連線支援 XMODEM、YMODEM 和 ZMODEM
- 預覽文字、程式碼、Markdown、圖片、音訊、影片、十六進位資料和字型
- PDF、SQLite、憑證和二進位檔案檢視器 *（外掛）*
- 從終端機跳到 SFTP 中的同一個目錄，也能把 SFTP 目錄傳回終端機

### 編輯器與 IDE

- 透過 SFTP、純 Shell 命令或遠端 Agent 開啟遠端 IDE，遠端 Agent 還提供符號索引、自動完成和檔案監看
- 把閒置的終端機轉換成 IDE，沿用相同的使用者、容器和目錄
- 多分頁、支援多選的專案檔案樹、專案搜尋，以及支援正規表示式和擷取群組的尋找與取代
- 可編輯最大 100 MiB 的檔案，並保留編碼、BOM 和換行字元
- 安全儲存與衝突處理，可選在切換分頁時自動儲存
- 重新啟動後還原已開啟的檔案和未儲存的修改
- Git 檢視：分支、工作樹、暫存、歷史、領先/落後提交數，以及合併或 rebase 狀態
- 偵測並執行專案工作
- 內建 15 種語言的語法高亮，另有 20 多種語言可透過外掛加入 *（外掛）*
- Markdown 預覽，支援表格、公式和註腳

### 連接埠轉發與網路

- 本機、遠端和動態（SOCKS5）轉發，規則可以儲存，並能隨連線自動啟動
- 自動偵測伺服器上正在監聽的連接埠，一鍵轉發
- 獨立的 SSH 通道，無需開啟終端機就能執行，也可以隨應用程式啟動
- 重新連線後自動還原連接埠轉發，手動停止的規則維持停止
- 應用程式層級的代理伺服器設定；應用程式的網路請求使用系統信任的憑證（包括企業 CA）
- 連線拓撲檢視和臨時 Socket 偵錯

### 遠端桌面

- RDP 和 VNC，支援鍵盤、滑鼠、剪貼簿、縮放和重新連線 *（外掛）*
- RDP 多螢幕版面配置和網路品質設定檔 *（外掛）*
- 透過 VeNCrypt TLS 加密的 VNC *（外掛）*
- 經由 SSH 跳板主機連線 RDP 和 VNC *（外掛）*
- 用內建檢視器執行 WSLg 圖形應用程式（Windows）

### 主機工具

- 適用於本機和任何 SSH 伺服器
- CPU、記憶體、置換空間、磁碟、網路、負載和延遲，附趨勢圖
- 處理程序（傳送訊號、暫停與繼續、調整 nice 值）、服務（systemd、launchd、BSD 和 Windows 服務）、排程工作和套件；Windows 上還可以用 winget 升級和解除安裝
- 支援預設查詢和追蹤模式的日誌、附公開暴露提示的監聽連接埠，以及附空間不足警告的檔案系統
- Docker 容器：狀態、連接埠、啟動、停止、重新啟動和日誌
- GPU 和 NPU 監控，支援 NVIDIA、AMD ROCm、海光 DCU、華為昇騰、Intel XPU、摩爾線程 MUSA 和寒武紀
- tmux、Zellij 和 Herdr 工作階段：附加、建立、分割和重新命名
- 連線池和連線矩陣面板，以及終端機工具列中的 SSH 延遲顯示

### Taim Copilot AI

- 支援 OpenAI（包括 Responses API）、Anthropic、Gemini、DeepSeek、xAI Grok、小米 MiMo、Ollama 以及任何相容 OpenAI 的端點，並可調整思考強度
- 讀取你選定的終端機、檔案和設定作為上下文，並透過工具執行命令、操作互動式程式、編輯檔案和傳輸資料
- 唯讀、預設和免核准三種模式，可依類別設定工具權限和命令原則規則，破壞性或涉及憑證的命令會額外審查
- 圖片附件、對話分支、訊息編輯和排隊追問
- 平行運作的子代理、背景工作，以及中斷後能繼續執行的工作
- 透過 ACP 接入 Codex 和 Claude Code，並提供 OpenCode、Antigravity、Cursor、Grok Build、GitHub Copilot CLI、Qwen Code 和 Kimi CLI 的啟動器 *（外掛）*
- 透過 stdio、Streamable HTTP 或舊版 SSE 連線 MCP 伺服器
- 外部 MCP 控制：讓編輯器和其他 AI 工具透過 Taim 使用你儲存的連線，權限依工具群組授予，隨時可以撤銷
- [Agent Skills](../../docs/agent-skills.md)（`SKILL.md`），支援 `/skill-name` 自動完成
- Markdown 筆記知識庫，結合 BM25 關鍵字檢索和 HNSW 向量檢索，支援中日韓斷詞，預覽中可顯示 Mermaid 圖表

### 安全性

- 應用程式鎖定，支援 Touch ID（macOS）或 Windows Hello（Windows），鎖定期間連線照常運作
- 提權憑證：出現 sudo 或 su 提示時提供已儲存的密碼，可限定到本機、單一連線或主機比對規則，兩步驟驗證提示還可附帶 TOTP
- 操作稽核，支援篩選、保留期限，以及匯出為 JSON 或 CSV
- 加密的工作階段錄製，支援播放、拖曳進度和調整播放速度
- 外掛啟用前需要先檢查其權限

### 同步與備份

- 雲端同步支援 WebDAV、S3 相容儲存空間（包括阿里雲 OSS）、Git 存放庫、GitHub Gist、Dropbox、OneDrive、Google Drive 或 HTTP JSON
- 自選同步內容，合併多台裝置上的修改，並逐一處理衝突
- 復原備份，以及從中斷的同步中恢復
- 加密的 `.taim` 檔案，可搬移連線、連接埠轉發、設定、快捷命令和金鑰，匯入時可以選擇略過、重新命名、取代或合併
- 可攜模式：直接從資料夾執行，附獨立的加密金鑰庫
- 應用程式內更新，可選穩定版或 Beta 通道

### 個人化

- 淺色、深色或跟隨系統的外觀，應用程式主題和終端機主題分開設定，並附主題編輯器
- 背景支援圖片、動態圖片和影片，可以疊加霧光、粒子、流星、水面焦散等生成特效，另有額外的素材包 *（外掛）*
- 視窗透明度和圓角樣式
- 字型堆疊，支援獨立的中日韓字型、連字和字重；編輯器排版可以單獨設定
- 介面縮放、游標樣式、內距和動態效果設定
- 自訂快捷鍵；設定項目可以搜尋，頁面版面可以重新排列
- 11 種介面語言，支援輸入法和雙向文字

### 外掛

| 類型 | 執行方式 | 可存取的範圍 |
|---|---|---|
| **資訊清單** | 宣告式擴充 | 無；不執行任何程式碼 |
| **WASM** | Wasmtime/WASI 或獨立輔助處理程序 | 僅限被授予的主機功能 |
| **處理程序** | 一般本機處理程序 | 與本機程式相同，不受作業系統沙箱限制 |

請只安裝來自可信任來源的處理程序外掛。為 Taim 1.x 撰寫的外掛可能仍會出現在清單中，但 2.x 不會執行它們。

---

<div align="center">

<a href="../../docs/media/ai-terminal-demo.mp4">
  <img src="../../docs/media/ai-terminal-demo.gif" alt="Taim Copilot 在 Taim 中開啟終端" width="920">
</a>

*觀看 Taim Copilot 依照使用者請求，在 Taim 中開啟一個終端。*

</div>

---

## 安裝

[下載最新版本](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest)

| 作業系統 | x64 | ARM64 |
|---|---|---|
| **macOS** | DMG（Intel） | DMG（Apple Silicon） |
| **Windows** | 安裝程式（`.exe`）· 可攜版（`.zip`） | 安裝程式（`.exe`）· 可攜版（`.zip`） |
| **Linux** | AppImage · `.deb` · `.rpm` | AppImage · `.deb` · `.rpm` |

發行頁面還提供可攜版壓縮檔、簽章，以及用來驗證下載內容的 `sha256sums.txt` 檔案。

### macOS

如果手動安裝 DMG 時 Gatekeeper 阻擋開啟應用程式，請移除隔離屬性：

```bash
xattr -cr /Applications/Taim.app
```

### Windows

如果手動執行 `.exe` 安裝程式時 SmartScreen 顯示警告，請選擇 **其他資訊 → 仍要執行**。

### Linux

```bash
# AppImage
chmod +x Taim_*_linux_*.AppImage && ./Taim_*_linux_*.AppImage

# Debian / Ubuntu
sudo dpkg -i Taim_*_linux_*.deb && sudo apt-get install -f

# Fedora / RHEL-compatible
sudo dnf install ./Taim_*_linux_*.rpm

```

### 視窗無法正常繪製時

在環境變數中設定 `TAIM_RENDER_PROFILE=compatibility`，然後重新啟動 Taim。

### 快速入門

1. 開啟 **工作階段管理器** 新增伺服器，或從 `~/.ssh/config` 匯入主機。
2. 連線到伺服器，開啟終端機。
3. 在同一台伺服器上開啟 SFTP、連接埠轉發或 IDE。
4. 如需使用 Taim Copilot，請在 **設定** 中新增 AI 服務供應商。

---

需要從原始碼建置？請繼續閱讀下方的「從原始碼執行」章節。

---

## 內部實作

Taim 將終端、SSH、Telnet、RDP、VNC、SFTP、轉發、IDE、AI、插件和 CLI 整合在同一套 Rust 架構中。下方列出了面向開發者的技術細節。

<details>
<summary><strong>架構、SSH 內部、GPUI 外殼、重連、AI、插件與更多細節</strong></summary>
<br>

### 核心行程內直連，無 WebView 橋接

```text
GPUI 渲染迴圈
  WorkspaceApp / 分頁介面 / GPUI 檢視
        │ in-程序 Arc<> / async
領域 Crate
  NodeRouter → SshConnectionRegistry
  TerminalState ← SSH PTY channel
  SftpSession / ForwardingRuntime / IdeWorkspace
  Ai/ACP Entities / CloudSync / Plugin Runtimes
```

介面與 SSH/終端後端之間沒有序列化邊界。終端位元組直接修改 `TerminalState`，GPUI 讀取狀態並發出 GPU 繪製命令。

### 純 Rust SSH — russh (ring)

- **SSH 堆疊不依賴 OpenSSL/libssh2**：SSH 密碼學能力由 `ring` 提供
- 完整 SSH2：金鑰交換、通道、SFTP 子系統與連接埠轉發
- ChaCha20-Poly1305 / AES-GCM、Ed25519/RSA/ECDSA 金鑰
- SSH Agent：Unix `SSH_AUTH_SOCK` 與 Windows `\\.\pipe\openssh-ssh-agent`
- 多跳 ProxyJump，每一跳獨立認證

### Grace Period 智慧重連

1. 透過 SSH keepalive 偵測連線逾時，沒有 JavaScript timer throttle
2. 快照終端分割窗格、SFTP 傳輸、連接埠轉發與 IDE 檔案狀態
3. **Grace Period**：先探測舊連線 30 秒，網路切換時 TUI 應用有機會原地存活
4. 舊連線無法恢復時，新 SSH 連線會恢復轉發，並依傳輸策略重試或續傳，再重新開啟 IDE 檔案

Pipeline: `queued → snapshot → grace-period → ssh-connect → await-terminal → restore-forwards → retry-or-resume-transfers → restore-ide → verify → done`

### SSH 連線池與節點路由

- 一個實體 SSH 連線可被 terminal、SFTP、port forward 和 IDE 同時使用
- 每條連線都有 `connecting → active → idle → link_down → reconnecting` 狀態機
- UI 只按 `nodeId` 操作，`NodeRouter` 原子解析到底層 `connectionId`
- `NodeRuntimeStore` 保存程序內節點執行狀態並匯出拓撲快照；由工作區 helper 將快照寫入 `session_tree.json`，啟動時重新建立執行中的 handle
- 跳板機失效會級聯標記下游節點為 `link_down`

### Taim Copilot AI

Taim Copilot 採用 BYOK 模式，並在行程內建立上下文：

- 提供商：OpenAI、Anthropic、Gemini、Ollama 或任何 OpenAI 相容端點
- MCP：stdio 與 SSE 傳輸，支援工具探索與呼叫
- RAG：BM25 全文檢索、HNSW 向量索引、RRF 融合與 CJK 雙字詞斷詞器
- 傳送至提供商的訊息會過濾憑證模式；工作區上下文與操作仍由使用者控制
- API 金鑰存入系統鑰匙圈，並明確排除在結構化日誌和桌面核心訊息內容之外

### GPUI 桌面外殼

整個 UI 使用 GPUI 直接繪製，沒有 DOM/CSS/JavaScript rendering pipeline：

- 工作區分頁類型：本地終端、SSH、Telnet、序列埠、RDP、VNC、SFTP、IDE、Forwards、Settings、Plugin、Topology 等
- Binary pane tree 與可拖曳 divider，每個 terminal tab 最多 4 個 pane
- Command palette、global key bindings 與 sidebar 都使用 GPUI primitive
- 即時模式渲染直接回應 Rust 狀態變化，無需序列化往返

### 終端狀態與渲染

終端渲染先建模為 Rust 狀態，再由 GPUI 繪製：

- PTY 輸出進入 `TerminalState`；scrollback、cursor、selection、marks 與搜尋狀態都留在 Rust 中
- 渲染策略可在 Boost、Normal、Idle 之間切換，不需要等待瀏覽器事件迴圈配合
- Sixel 與 Kitty graphics 作為 terminal-owned assets 追蹤，而不是 DOM node 或 canvas overlay
- 分割窗格共享同一套工作區狀態，分頁恢復與重連可以一起快照終端拓撲

### SFTP 與 IDE 工作區

遠端檔案屬於同一個 node 工作區，而不是割裂的附屬功能：

- SFTP session 透過 `NodeRouter` 與連線代次解析；重連時可以重新取得有效 session，但舊代次操作不會被新連線靜默替換
- 傳輸佇列獨立追蹤方向、進度、重試狀態與速度限制，不依賴目前可見的檔案窗格
- IDE 分頁同時保存未儲存緩衝區、遠端路徑、衝突狀態與復原中繼資料
- Backend 支援時，remote writes 使用 staged/atomic behavior，避免普通 editing flow 出現 partial writes

### 外掛、CLI 與診斷

原生分支把擴充功能與支援介面保持在 Rust 原生邊界內：

- 外掛支援 manifest-only、WASM 與一般程序三種路徑。WASM 使用內建的 Wasmtime/WASI 執行階段；程序外掛是沒有作業系統級沙箱的本機程序，需要另外判斷信任邊界。
- CLI 直接連結領域 crate，涵蓋 doctor、settings、connections、forwards、便攜包、備份與報告
- 診斷優先輸出計數、路徑、功能旗標與脫敏提示，避免暴露含密鑰的原始負載
- 會修改狀態的 CLI flows 使用 dry-run 計畫、`--yes` guards 與回滾備份

### 連接埠轉發 — 無鎖 I/O

- Local `-L`、Remote `-R`、Dynamic SOCKS5 `-D`
- SSH Channel 由單一 `ssh_io` task 持有，避免 `Arc<Mutex<Channel>>`
- 支援重連自動恢復、終止回報與閒置逾時

### trzsz 內聯檔案傳輸

trzsz 繼續走 terminal stream，不需要額外 port 或 remote agent：

- Upload/download 復用既有 terminal stream
- 可穿透 ProxyJump chain
- Native file picker 不受 browser memory 限制
- 支援 bidirectional、directory transfer 與 configurable limits

### `.taim` 加密匯出

- **ChaCha20-Poly1305 AEAD** authenticated encryption
- **Argon2id KDF**：256 MB memory cost、4 iterations，提高 GPU brute-force 成本
- 覆蓋 connections、forwards、settings、快捷命令、外掛設定與便攜密鑰

</details>


---

## 從原始碼執行

**需求：**Rust 工具鏈（2024 Edition）以及能夠執行 GPUI 的桌面環境。

```sh
cargo run
TAIM_RENDER_PROFILE=compatibility cargo run
./scripts/build/build-cli.sh
./scripts/build/build-agent.sh
```

### 整體架構

桌面版的介面、終端機工作階段與 SSH 在同一個 Rust 行程中執行，選用的遠端代理程式與平台輔助程式則獨立執行。終端機模擬器處理來自本機 PTY 或 SSH 通道的輸出，再由 GPUI 繪製。瀏覽器版共用同一套模擬器、畫布及工作區外框，通訊則由瀏覽器端負責。

`NodeRouter` 從以 DashMap 為基礎的連線池 `SshConnectionRegistry` 中分配連線，因此終端機窗格、SFTP、連接埠轉發和編輯器會共用每台伺服器的一條 SSH 連線，除非某個終端機設定為使用獨立連線。每條連線都會經歷 `connecting → active → idle → link_down → reconnecting` 這些狀態。跳板主機發生故障時，其後方的伺服器會進入 `link_down`。每條轉發規則都有自己的監聽器。重新連線後，SFTP 工作階段會在新連線上重新取得，而在舊連線上發起的操作絕不會被悄悄轉移到新連線。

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

延伸閱讀（英文）：[開發指南](../../docs/development/README.md)、[crate 地圖](../../docs/development/crate-map.md)和[架構概覽](../../docs/user-guide/en/architecture.md)。

---

使用 Nix 時，可以執行 `nix build .#taim`、`nix run .` 或 `nix develop`。

---

## CLI

無介面的 `taim` CLI 無需啟動桌面應用程式，適合自動化、CI 與診斷。

```sh
cargo run -p oxideterm-cli -- doctor --strict
cargo run -p oxideterm-cli -- settings validate --strict --json
cargo run -p oxideterm-cli -- connections search prod
cargo run -p oxideterm-cli -- forwards list --format json
cargo run -p oxideterm-cli -- cloud-sync push --dry-run --json
cargo run -p oxideterm-cli -- oxide export ./profile.taim --connection prod --password-stdin
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
cargo run -p oxideterm-cli -- completion install zsh --force
```

### 命令列工具

在 **設定 → 一般 → CLI 伴侶工具** 中安裝 `taim` 命令。它和應用程式共用同一份設定，不開啟視窗也能檢查、撰寫腳本和備份你的設定，還能從任何 Shell 開啟新的分頁。會修改內容的命令可以先用 `--dry-run` 檢視計畫，加上 `--yes` 才會真正執行，並保留可復原的備份。

```bash
taim terminal --cwd ~/project
taim doctor --strict
taim connections search prod
taim forwards list --format json
taim oxide export ./profile.taim --connection prod --password-stdin
```

提供 Bash、Zsh、Fish、PowerShell 和 Elvish 的 Shell 自動完成。完整命令請見 [CLI 指南（英文）](../../docs/user-guide/en/cli.md)。

---

<a id="install"></a>

---

## 技術棧

| 層級 | 技術 | 說明 |
|---|---|---|
| 介面框架 | GPUI（Zed） | GPU 加速的即時模式介面，純 Rust 實作 |
| 執行環境 | Tokio + DashMap | 非同步執行環境與並行映射 |
| SSH | russh（`ring`） | SSH 堆疊不依賴 OpenSSL/libssh2，支援 SSH Agent |
| 終端 | portable-pty + alacritty_terminal | 本機偽終端、終端模擬與 Sixel/Kitty 圖形 |
| 外掛 | Wasmtime/WASI 與程序路徑 | manifest-only、受控 WASM 宿主呼叫，以及需要明確授權的本機程序 |
| AI 與檢索 | SSE + BM25 + HNSW | 提供商串流、CJK 雙字詞與 RRF 融合 |
| 編輯器 | tree-sitter（語法）、自訂緩衝區 | 多語言，基於 SFTP |
| 加密 | ChaCha20-Poly1305 + Argon2id | AEAD + 記憶體困難型 KDF（256 MB） |
| 國際化 | oxideterm-i18n | 內建載入器，內建 11 種介面語言 |

---

## 安全

| 關注點 | 實作 |
|---|---|
| 已儲存憑證 | macOS 鑰匙圈 / Windows Credential Manager / libsecret |
| 記憶體中的秘密 | 持有秘密的型別和暫存緩衝區在支援的所有權邊界使用 `zeroize` / `Zeroizing` |
| 診斷 | 支援報告優先輸出結構化中繼資料和脫敏提示，避免攜帶秘密的原始內容 |
| AI 上下文 | 傳送至提供商的訊息會過濾憑證模式；工作區上下文與操作仍由使用者控制 |
| `.taim` | ChaCha20-Poly1305 + Argon2id |
| CLI 寫入 | dry-run 計畫、`--yes` 保護和回滾備份 |
| 主機金鑰 | 使用 `~/.ssh/known_hosts` 的 TOFU，拒絕未預期變更 |
| 外掛 | manifest-only、受控 WASM 宿主 API 或需要明確授權的本機程序 |

## 隱私與安全性

- 儲存的密碼和金鑰存放在系統鑰匙圈中（macOS 鑰匙圈、Windows 認證管理員，或 Linux 上的 libsecret）。AI 服務供應商的金鑰不會寫入應用程式日誌。
- 記憶體中的機密資料在釋放時會被清除歸零（zeroize）。
- 主機金鑰在首次連線時信任，之後都與 `~/.ssh/known_hosts` 核對；金鑰發生變化時會拒絕連線。
- 傳送給 AI 服務供應商的文字會先經過憑證遮蔽處理。
- 工作階段錄製預設關閉。錄製內容加密保存在你的裝置上，不參與雲端同步，也不會記錄你的鍵盤輸入。
- 通知與稽核預設關閉。開啟後，資料保存在你的裝置上，敏感細節會加密，而且只記錄 Taim 內部發生的操作。
- `.taim` 檔案使用 ChaCha20-Poly1305 加密，金鑰由 Argon2id 衍生（256 MB 記憶體，4 次迭代）。

---

<a id="build-from-source"></a>

---

## 合法使用提醒

Taim 依 GPL-3.0-only 授權發布，不附加額外的授權限制。使用時，請僅存取你擁有或已取得明確授權的系統、網路和裝置，並遵守適用法律。請勿使用 Taim 從事未經授權的存取、服務干擾或規避存取控制。

---

## 貢獻

歡迎貢獻程式碼、文件、翻譯、插件、測試與問題重現。較大的改動或範圍明確的修正請先透過 Issue 討論。

```sh
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
```


---

## 支援與維護

帶有可重現步驟和脫敏診斷資訊的 bug 回報與回歸問題會優先處理。功能請求會根據範圍、安全性以及是否符合 Taim 的遠端伺服器工作區方向來評估。

<p align="center">
  <a href="https://github.com/AnalyseDeCircuit/oxideterm/stargazers">
    <img src="https://img.shields.io/github/stars/AnalyseDeCircuit/oxideterm?style=social" alt="GitHub stars">
  </a>
</p>

如果 Taim 幫助了你的工作流，GitHub Star、問題重現、翻譯修正或插件都能讓專案更容易繼續推進。


---

## 連結

- [LINUX DO](https://linux.do/)


---

## 授權

**GPL-3.0-only**。詳細的第三方聲明請見 [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md)，其他通知請見 [`NOTICE`](../../NOTICE)。

---

## 致謝

感謝 `russh`、`GPUI`、`alacritty_terminal`、`portable-pty`、`wasmtime` 和 `tree-sitter`。
