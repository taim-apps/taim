<h1 align="center">⚡ Taim</h1>

<p align="center">
  <strong>リモートサーバー向け AI 搭載ネイティブ運用ワークスペース — 純粋 Rust ネイティブアプリ</strong>
  <br>
  SSH、Mosh、Telnet、シリアル、RDP/VNC、SFTP、ポート転送、軽量編集を 1 つのネイティブワークスペースに。
  <br>
  GPU 直接レンダリング。無料、アカウント不要。
  <br>
  <strong>Electron 不使用。 WebView の同梱なし。テレメトリなし。サブスクリプションなし。BYOK 優先。OpenSSL/libssh2 に依存しない純 Rust SSH。</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-2.0.30-blue" alt="Version">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="Platform">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="License">
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange" alt="Rust 2024">
  <img src="https://img.shields.io/badge/ui-GPUI-green" alt="GPUI">
</p>

<p align="center">
  <sub>オープンソース、ローカルファースト、GPUI による GPU レンダリング。</sub>
</p>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.zh-Hans.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.es.md">Español</a> | <a href="README.it.md">Italiano</a> | <a href="README.pt-BR.md">Português</a> | <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <img src="../../docs/media/taim-native-hero.png" alt="Taim の機能概要" width="920">
</p>

[![ダウンロード数](https://img.shields.io/github/downloads/AnalyseDeCircuit/oxideterm/total)](https://github.com/AnalyseDeCircuit/oxideterm/releases)

[**ダウンロード**](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest) ·
[**ドキュメント**](https://oxideterm.app) ·
[**変更履歴**](../../.github/release-notes/stable-changelog.md) ·
[**問題を報告**](https://github.com/AnalyseDeCircuit/oxideterm/issues) ·
[**WeChat 交流グループ**](https://github.com/AnalyseDeCircuit/oxideterm/issues/752) ·
[**LINUX DO コミュニティ**](https://linux.do/)

> **Note — Taim is a fork.** This project is distributed by **Lytton** (China) as an independent product named **Taim**. It is derived from the upstream open-source project **OxideTerm** (original author **AnalyseDeCircuit**), licensed under **GPL-3.0-only**. The GPL-3.0 license text continues to govern every copy of this distribution. See [`LEGAL.md`](../../LEGAL.md) for the user-facing legal notice and see [`FORK.md`](../../FORK.md) for the project-level fork manifest covering upstream attribution, downstream redistribution obligations, trademarks, and issue triage. The upstream repository is at <https://github.com/AnalyseDeCircuit/OxideTerm>; Taim source is published at <https://gitee.com/lyttonlee/taim-app>.

---

## Taim とは

Taim は SSH とリモート運用のためのオープンソースワークスペースです。ターミナル、ファイル、ポート転送、ホストツール、リモートデスクトップを一つの画面で扱えます。

**できること：**

- SSH、Mosh、Telnet、シリアル、RDP/VNC、SFTP、ポート転送、ローカルシェル、軽量編集を一つのワークスペースで管理
- Grace Period 再接続により、短いネットワーク断の間もリモート作業を維持
- 自分の AI プロバイダーを使い、Taim Copilot に実行中のセッションの確認と承認済みワークスペース操作を依頼

接続情報と運用データは利用者が管理します。Taim Copilot は利用者自身の AI プロバイダーを使用し、アカウント登録は不要です。

---

<details>
<summary><b>Taim 1.x とのメモリー比較</b></summary>

Tauri（1.x）からネイティブ GPUI（2.0）への移行前後のアイドル時メモリーです。1.x の値には WebView プロセスを含みます。

| プラットフォーム | 1.x（Tauri） | 2.0（ネイティブ） | 削減率 |
|---|---:|---:|---:|
| macOS | 318.7 MB | 81.3 MB | 74% |
| Windows | 182.4 MB | 23.5 MB | 87% |

![システムのプロセス監視で比較した Taim 1.x と 2.0 のアイドル時メモリー](../../docs/screenshots/oxideterm-memory-comparison.png)

</details>

---

## なぜ Taim か？

- SSH、Telnet、シリアル、RDP/VNC、SFTP、ポート転送、ローカルシェルを一つのデスクトップアプリに統合
- 短いネットワーク断に対応する Grace Period 再接続
- 自分の AI 認証情報と承認済み操作を使う Taim Copilot
- Electron と組み込みブラウザーランタイムを使わない GPUI インターフェース


---

## スクリーンショット

以下のスクリーンショットでは、Taim のターミナル、ファイル、編集、転送ワークフローを紹介します。

スクリーンショット内の接続先、待ち受けポート、ファイル、エディターの内容はデモ用です。

### ホーム画面

ホーム画面から、保存した接続を開き直したり、ローカルターミナルを開いたり、接続設定をインポートしたりできます。

![保存した接続とクイックアクションが並ぶ Taim のホーム画面](../../docs/screenshots/welcome.png)

### 混合ワークスペース

SSH ターミナル、ローカルターミナル、Markdown ノート、SFTP を 1 つのタブに配置できます。ローカルと複数のサーバーのページを、最大 16 ペインで自由に組み合わせられます。

![SSH、ローカルターミナル、ノート、SFTP を組み合わせた 4 ペインのワークスペース](../../docs/screenshots/mixed-workspace.png)

### セッション管理

保存した接続をグループで整理し、SSH 設定や他のクライアントからインポートできます。

![デモ用の接続をグループで表示するセッション管理画面](../../docs/screenshots/session-manager.png)

### ターミナル

SSH セッションの画面です。サイドバーから同じサーバーの追加ターミナル、SFTP、IDE、ポート転送を開けます。

![カラー出力と、サイドバーに接続操作を表示した SSH ターミナル](../../docs/screenshots/terminal/SSHTERMINAL.png)

### ファイル

ローカルとリモートのフォルダーを左右に並べ、下部に転送キューを表示します。

![転送キュー付きの 2 ペイン SFTP ファイルマネージャー](../../docs/screenshots/sftp/sftp.png)

### IDE

リモートプロジェクトを開き、ファイルをタブで編集できます。

![内蔵 IDE で開いたリモートプロジェクト](../../docs/screenshots/miniIDE/miniide.png)

### ポート転送

サーバーで待ち受け中のポートを一覧表示し、クリックで転送できます。Jupyter などにはクイック転送も使えます。

![クイック転送とサーバーの待ち受けポート一覧を表示するポート転送画面](../../docs/screenshots/PORTFORWARD/PORTFORWARD.png)

### リモートデスクトップ

ワークスペースのタブで RDP デスクトップを開けます。下部から表示サイズの調整や再接続ができます。

![Taim のワークスペースで開いた RDP デスクトップ](../../docs/screenshots/rdp-desktop.png)

### プラグインマネージャー

インストール済みのプラグインを管理し、マーケットプレイスを閲覧できます。

![インストール済みプラグインの一覧とカテゴリーフィルター](../../docs/screenshots/plugin-manager.png)

### クラウド同期

自分のサーバーで行う暗号化同期の状態と履歴を確認できます。

![デモ用のバージョン情報と最近のアクティビティを表示するクラウド同期画面](../../docs/screenshots/cloud-sync.png)

<details>
<summary><b>Docker コンテナ内のファイルを編集する方法を見る</b></summary>

![Taim で Docker コンテナ内のファイルを編集して保存する様子](../../docs/media/container-file-edit.gif)

</details>


---

## リモート運用のための設計

Taim は接続、ファイル、転送、ホストツール、自動化、AI コンテキストを一つの Rust ワークスペースにまとめます。各ツールは同じサーバー識別情報とセッションライフサイクルを共有します。

| 項目 | 同梱ブラウザー方式 | Taim |
|---|---|---|
| **描画** | ブラウザーエンジンと Web レイアウト | GPU サーフェス上の GPUI |
| **ターミナルのデータフロー** | WebSocket → JS イベントループ → xterm.js | Rust 入力 → `TerminalState` の変更 → GPUI 描画 |
| **接続ライフサイクル** | フロントエンドとバックエンドに分散 | プロセス内の単一接続・再接続パイプライン |
| **AI コンテキスト** | アプリケーションブリッジを通じて複製 | ユーザー承認のもとアクティブなワークスペースから構築 |
| **プラグインランタイム** | ブラウザースクリプト環境 | 権限範囲を限定した WASM ランタイム |
| **CLI** | デスクトップアプリの起動が必要 | Crate に直接リンクするスタンドアロンバイナリ |
| **ランタイム境界** | デスクトップラッパーとブラウザーランタイム | 同梱ブラウザーランタイムのないネイティブプロセス |


---

## 機能

| カテゴリ | 機能 |
|---|---|
| **セッション管理とインポート** | 保存済み接続の検索・並べ替え・グループ化・ネストを、タグ・色・アイコン・メモ付きで扱えます。`~/.ssh/config`（`Match`、`ProxyJump`、`RemoteCommand` を含む）および SecureCRT、Xshell、Termius、MobaXterm、WindTerm、Electerm、FinalShell、XTerminal から保存前のプレビュー付きでインポートでき、インポートしたホストは設定ファイルに合わせて更新されます。保存済みの接続は再エクスポートできます |
| **ポータブル版とインストール経路** | Windows は x64/ARM64 インストーラーとポータブル版 `.zip`、macOS は DMG と app アーカイブ、Linux は AppImage・`.deb`・`.rpm` を提供します。リリース資産には署名と検証用の `sha256sums.txt` が含まれ、Nix では `nix build .#taim` が使えます |
| **コマンドバーと補完** | 複数行入力、履歴、組み込みおよびカスタム補完、ピン留め可能なグループを持つクイックコマンド、終了ステータスを保持するコマンド折り畳みを備えた下部コマンドバー |
| **ターミナルと接続** | ローカルシェル、SSH、Mosh、Telnet、シリアル、分割ペイン、自由入力モード、設定可能なセッションログ、ペインレイアウトとドラッグ可能な区切り線を備えたネイティブ tmux -CC コントロールモード、名前付きブロードキャストグループ、複数ターゲットへの高度なコマンド送信、マルチホップ、安定した再接続 |
| **ファイルとリモート編集** | SFTP、転送キュー、ブックマーク、安全な書き込み、プロジェクトツリー、タブ編集 |
| **転送とネットワーク** | ローカル・リモート・動的 SOCKS5 転送、保存ルール、ソケットデバッグ |
| **ホスト運用とリモートデスクトップ** | 監視、プロセス、サービス、ログ、ポート、タスク、ディスク、パッケージ、コンテナ、tmux、RDP、VNC |
| **Taim Copilot と自動化** | 自分の AI プロバイダー、MCP、ローカル RAG、Agent Skills、プロバイダー対応の推論コントロール、承認済み操作、暗号化同期、CLI |
| **拡張とカスタマイズ** | manifest-only、WASM、プロセス型プラグイン、カスタムタブ、クイックコマンド、テーマ、背景、ショートカット、11 言語 |

---

## 機能の詳細

*（プラグイン）* と記載された機能は、アプリ内のプラグインマーケットからインストールします。

### ワークスペース

- セッション管理：保存接続の検索、並べ替え、グループ化、インポート／エクスポート、入れ子のグループ、タグ、色、アイコン、メモ
- `~/.ssh/config` から `Match` ブロック、`ProxyJump` チェーン、`RemoteCommand` を取り込み、取り込んだホストを最新に維持
- SecureCRT、Xshell、Termius、MobaXterm、WindTerm、Electerm、FinalShell、XTerminal（SSH）から保存前のプレビュー付きで取り込み
- 全タブ、グローバルページ、ローカルターミナル、サーバー単位でタブを絞り込み；非表示のセッションも実行を継続
- 1 タブに最大 16 ペイン；ターミナル、SFTP、IDE、転送、ノート、設定、リモートデスクトップを混在可能
- セッションを切断せずタブを独立ウィンドウへ移動し、元に戻す
- 開いている 2–16 個のターミナルを再接続せずグリッド配置
- 操作と保存接続のコマンドパレット、1 ページに集中する Zen モード
- シェル、開始ディレクトリ、アイコンを持つローカルターミナルプロファイル
- 起動時にワークスペース、ウィンドウサイズ、全画面状態、モニター位置を復元

### ターミナル

- Unix シェル、コマンドプロンプト、Windows PowerShell、PowerShell Core、Git Bash、Nushell を自動検出
- ドラッグできる区切り線で分割；新しいローカルペインは作業ディレクトリを引き継ぐ
- 正規表現、大文字小文字、複数行検索；検索状態はペインごとに保持
- Bash、Zsh、Fish、Nushell、PowerShell のシェル統合：ディレクトリ、終了コード、コマンドマークを追跡し、アプリからリモートに導入
- 完了したコマンド出力を折りたたみ、終了状態を保持
- 複数行入力、履歴、組み込み・カスタムのコマンド補完、クイックコマンドを備えたコマンドバー
- あいまい検索による履歴候補と、再起動後も残る接続別履歴（任意）
- マウスで現在のコマンドを編集できる自由入力モード
- 複数行の貼り付けを送信前に編集；元に戻す操作とコードフェンスの除去に対応
- 文字列や正規表現で出力を検知し、入力送信、クイックコマンド、プログラム起動、クリック可能な操作への変換を実行
- エラー、Git 状態、権限、アドレス、日付など無着色の出力を意味に応じて着色；キーワード／正規表現の強調も可能
- クリック可能な URL とファイルパス、ミリ秒精度の行タイムスタンプ、タブの未読出力マーク
- Sixel／Kitty グラフィックスと Kitty アニメーション
- ペイン配置とドラッグ可能な区切り線を備えたネイティブ `tmux -CC` 制御モード
- 複数端末への同期入力グループ、速度・間隔・反復を指定できるテキスト／16 進コマンド送信
- クイックコマンドのグループ、固定表示、テキスト／選択／秘密パラメーター、ホスト別表示ルール
- セッションログのファイル名テンプレート、サイズ・保存期間制限、任意の ANSI；`.cast` 録画と内蔵プレーヤー
- ローカルと対応 SSH セッションで、Vim、Neovim、Emacs の選択範囲をコピー、切り取り、貼り付け
- 接続別の Backspace／Delete シーケンスと文字エンコーディング

### 接続

- パスワード、秘密鍵、OpenSSH 証明書、管理鍵、SSH Agent、キーボード対話認証、Kerberos に対応
- SSH Agent の自動検出と独自エンドポイント（macOS/Linux：`SSH_AUTH_SOCK`、Windows：`\\.\pipe\openssh-ssh-agent`）、Agent 転送
- Ed25519、RSA、ECDSA 鍵と ChaCha20-Poly1305／AES-GCM；アルゴリズム順序の調整と旧サーバー互換設定
- サーバーや各踏み台で一致する認証プロンプトに TOTP を生成・自動入力
- PIN とタッチ確認付き FIDO 鍵（`ed25519-sk`、`ecdsa-sk`）*（プラグイン）*
- 各段で個別認証する踏み台チェーン、HTTP CONNECT／SOCKS5 上流プロキシ、ProxyCommand
- 猶予期間付き再接続で新接続に転送を復元し、転送を再開してエディターのファイルを再度開く
- サーバーごとに接続共有、または新規ターミナルごとに個別認証
- 信頼済み／非信頼の X11 転送
- 保存しない一時接続と、アプリを開く `ssh://`、`telnet://`、`mosh://`、`rdp://`、`vnc://` リンク
- 適応型ローカルエコー予測付き Mosh *（プラグイン）*
- オプション交渉、プロキシ経由接続、改行設定に対応した Telnet
- シリアルのボーレート、データビット、パリティ、ストップビット、フロー制御、16 進入出力、Break／DTR／RTS
- Nordic UART Service または独自 GATT 特性による Bluetooth LE ターミナル

### ファイルと転送

- ローカル／リモートの 2 ペイン管理、ブックマーク、パス補完、リスト／ツリー表示
- 接続ごとにローカル／リモートのパスを組で保存
- 並列転送、速度制限、残り時間、一時停止、再開、再試行；中断した SFTP 転送は再起動後に一時停止状態で復元
- 競合時は上書き、スキップ、名前変更を 1 ファイルまたは全体に適用
- SFTP サブシステムのないホストでは SCP に自動切り替え
- 独立 SFTP 接続と、アプリを経由するサーバー間転送
- FTP と明示的 FTPS
- SSH ターミナルにファイルをドロップし、現在のディレクトリへアップロード
- リモートシェルで `trz`/`tsz`（trzsz）、`rz`/`sz`（ZMODEM）；シリアルで XMODEM、YMODEM、ZMODEM
- テキスト、コード、Markdown、画像、音声、動画、16 進、フォントのプレビュー
- PDF、SQLite、証明書、バイナリのビューアー *（プラグイン）*
- ターミナルと SFTP で同じディレクトリを開き、SFTP のディレクトリをターミナルに送信

### エディターと IDE

- SFTP、単純なシェルコマンド、またはシンボル索引・補完・ファイル監視を提供するリモート Agent 経由の IDE
- アイドル状態のターミナルを同じユーザー、コンテナー、ディレクトリで IDE に変換
- タブ、複数選択可能なプロジェクトツリー、プロジェクト検索、正規表現・キャプチャーグループによる置換
- 最大 100 MiB のファイルを扱い、エンコーディング、BOM、改行を保持
- 競合を扱う安全な保存、タブ切り替え時の任意の自動保存
- 開いたファイルと未保存の変更を再起動後に復元
- Git のブランチ、worktree、ステージ、履歴、先行／遅延コミット数、マージ／リベース状態の表示
- プロジェクトタスクの検出と実行
- 内蔵 15 言語、追加で 20 以上の言語プラグインによる構文強調 *（プラグイン）*
- 表、数式、脚注に対応した Markdown プレビュー

### ポート転送とネットワーク

- ローカル／リモート／動的 SOCKS5 転送と、接続時に自動開始できる保存ルール
- サーバーの待ち受けポートを検出してワンクリック転送
- ターミナル不要の独立 SSH トンネル、任意でアプリ起動時に開始
- 再接続で転送を復元；手動停止したルールは停止を維持
- アプリ全体のプロキシと、企業 CA を含むシステム信頼証明書によるネットワーク要求
- 接続トポロジー表示と一時的なソケットデバッグ

### リモートデスクトップ

- キーボード、マウス、クリップボード、拡大縮小、再接続対応の RDP／VNC *（プラグイン）*
- 複数モニターとネットワーク品質プロファイルに対応する RDP *（プラグイン）*
- VeNCrypt TLS 経由の VNC *（プラグイン）*
- SSH 踏み台経由の RDP／VNC *（プラグイン）*
- 内蔵ビューアーで WSLg アプリを表示（Windows）

### ホストツール

- ローカルマシンと任意の SSH サーバーに対応
- CPU、メモリー、スワップ、ディスク、ネットワーク、負荷、遅延と履歴グラフ
- プロセス（シグナル、停止・再開、nice）、サービス（systemd、launchd、BSD、Windows）、予定タスク、パッケージ；Windows の winget 更新・削除
- プリセットと追跡モード付きログ、公開状態を示す待ち受けポート、空き容量警告付きファイルシステム
- Docker の状態、ポート、開始、停止、再起動、ログ
- NVIDIA、AMD ROCm、Hygon DCU、Huawei Ascend、Intel XPU、Moore Threads MUSA、Cambricon の GPU／NPU 監視
- tmux、Zellij、Herdr セッションの接続、作成、分割、名前変更
- 接続プール／接続マトリックスのダッシュボード、ターミナルバーの SSH 遅延表示

### Taim Copilot AI

- OpenAI（Responses API 含む）、Anthropic、Gemini、DeepSeek、xAI Grok、Xiaomi MiMo、Ollama、OpenAI 互換エンドポイントと推論強度設定
- 選択したターミナル、ファイル、設定をコンテキストに使用し、コマンド、対話プログラム操作、ファイル編集、データ転送を実行
- 読み取り専用、標準、承認不要のモード、ツール分類別権限、コマンドポリシー、破壊的操作や認証情報に関する追加審査
- 画像添付、会話分岐、メッセージ編集、続く質問のキュー
- 並列サブエージェント、バックグラウンドタスク、中断後のタスク再開
- ACP 経由の Codex／Claude Code、OpenCode、Antigravity、Cursor、Grok Build、GitHub Copilot CLI、Qwen Code、Kimi CLI のランチャー *（プラグイン）*
- stdio、Streamable HTTP、従来の SSE 経由で MCP サーバーに接続
- 外部 MCP 制御：エディターや他の AI ツールから保存接続を利用；ツールグループ単位の権限付与・取り消し
- [Agent Skills](../../docs/agent-skills.md)（`SKILL.md`）と `/skill-name` 補完
- BM25・HNSW ベクトル検索、CJK 分かち書き、Mermaid プレビュー付き Markdown ノート知識ベース

### セキュリティー

- Touch ID（macOS）／Windows Hello（Windows）でアプリをロックし、接続は維持
- sudo／su のプロンプトに保存パスワードを提示；ローカル、単一接続、ホストパターンに限定でき、2 段階プロンプトの TOTP にも対応
- フィルター、保存期間、JSON／CSV 出力付き操作監査
- 暗号化セッション録画、再生位置移動と再生速度調整
- プラグイン有効化前の権限確認

### 同期とバックアップ

- WebDAV、S3 互換ストレージ（Alibaba Cloud OSS 含む）、Git リポジトリー、GitHub Gist、Dropbox、OneDrive、Google Drive、HTTP JSON によるクラウド同期
- 同期対象を選び、複数端末の変更をマージして競合を個別解決
- ロールバック用バックアップと、中断した同期からの復旧
- 接続、転送、設定、クイックコマンド、鍵を暗号化 `.taim` に格納；インポート時にスキップ、名前変更、置換、マージ
- 専用暗号化キーストアを持つフォルダーからのポータブル動作
- Stable／Beta チャンネルによるアプリ内更新

### カスタマイズ

- ライト／ダーク／システム外観、アプリとターミナル別テーマ、テーマエディター
- 背景画像、アニメーション、動画、霧・粒子・流星・水面コースティクスなどの生成効果；追加素材パック *（プラグイン）*
- ウィンドウの不透明度と角のスタイル
- 独立 CJK フォント、合字、ウェイトのフォントスタックと、エディター固有の組版
- UI 倍率、カーソル、余白、動きの設定
- 独自ショートカット、検索・並べ替え可能な設定
- 11 言語、IME 入力、双方向テキスト

### プラグイン

| 種類 | 実行方式 | アクセス範囲 |
|---|---|---|
| **マニフェスト** | 宣言的拡張 | なし；コード実行なし |
| **WASM** | Wasmtime/WASI または補助プロセス | 許可されたホスト機能のみ |
| **プロセス** | 通常のローカルプロセス | ローカルプログラムと同じ；OS サンドボックスなし |

プロセス型プラグインは信頼できる配布元からのみ導入してください。1.x 向けは一覧に出る場合がありますが、2.x では実行しません。

---

<div align="center">

<a href="../../docs/media/ai-terminal-demo.mp4">
  <img src="../../docs/media/ai-terminal-demo.gif" alt="Taim Copilot が Taim 内でターミナルを開くデモ" width="920">
</a>

*Taim Copilot がユーザーの依頼に従い、Taim 内でターミナルを開く様子です。*

</div>

---

## インストール

[最新リリースをダウンロード](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest)

| OS | x64 | ARM64 |
|---|---|---|
| **macOS** | DMG（Intel） | DMG（Apple Silicon） |
| **Windows** | インストーラー（`.exe`）· ポータブル（`.zip`） | インストーラー（`.exe`）· ポータブル（`.zip`） |
| **Linux** | AppImage · `.deb` · `.rpm` | AppImage · `.deb` · `.rpm` |

リリースページにはポータブル版、署名、検証用 `sha256sums.txt` もあります。

### macOS

DMG から手動でインストールし、Gatekeeper にブロックされた場合は、隔離属性を解除してください。

```bash
xattr -cr /Applications/Taim.app
```

### Windows

`.exe` インストーラーを手動で実行して SmartScreen の警告が表示された場合は、**詳細情報 → 実行**を選択してください。

### Linux

```bash
# AppImage
chmod +x Taim_*_linux_*.AppImage && ./Taim_*_linux_*.AppImage

# Debian / Ubuntu
sudo dpkg -i Taim_*_linux_*.deb && sudo apt-get install -f

# Fedora / RHEL-compatible
sudo dnf install ./Taim_*_linux_*.rpm

```

### ウィンドウが描画されない場合

環境変数 `TAIM_RENDER_PROFILE=compatibility` を設定し、Taim を再起動してください。

### はじめに

1. **セッションマネージャー**でサーバーを追加するか、`~/.ssh/config` から取り込みます。
2. 接続してターミナルを開きます。
3. 同じサーバーから SFTP、ポート転送、IDE を開きます。
4. Taim Copilot を使うには、**設定**で AI プロバイダーを追加します。

---

ソースからビルドする場合は、下の「ソースから実行」セクションを参照してください。

---

## 内部構造

Taim はターミナル、SSH、Telnet、RDP、VNC、SFTP、ポート転送、IDE、AI、プラグイン、CLI を一つの Rust アーキテクチャにまとめています。技術的な詳細を以下に示します。

<details>
<summary><strong>アーキテクチャ, SSH 内部, GPUI シェル, 再接続, AI, プラグインなど</strong></summary>
<br>

### アーキテクチャ — プロセス内コア、WebView ブリッジなし

```text
GPUI 描画ループ
  WorkspaceApp / タブ画面 / GPUI ビュー
        │ プロセス内 Arc<> / async
ドメイン Crate
  NodeRouter → SshConnectionRegistry
  TerminalState ← SSH PTY channel
  SftpSession / ForwardingRuntime / IdeWorkspace
  Ai/ACP Entities / CloudSync / Plugin Runtimes
```

UI と SSH/ターミナルバックエンドの間にシリアライズ境界はありません。ターミナルのバイト列は `TerminalState` を直接変更し、GPUI が状態を読み取って GPU 描画命令を発行します。

### 純粋な Rust SSH — russh (ring)

- **SSH スタックは OpenSSL/libssh2 に非依存** — SSH 暗号処理には `ring` を使用
- 完整 SSH2: 鍵交換、チャネル、SFTP サブシステム、ポート転送
- ChaCha20-Poly1305 / AES-GCM、Ed25519/RSA/ECDSA 鍵
- SSH Agent: Unix (`SSH_AUTH_SOCK`) と Windows (`\\.\pipe\openssh-ssh-agent`)
- 各ホップで独立して認証する多段 ProxyJump

### Grace Period 付きスマート再接続

1. JavaScript timer throttling なしで SSH keepalive timeout を検出
2. ターミナルペイン、SFTP 転送、転送、IDE ファイルをスナップショット
3. Grace Period 中に旧接続を 30 秒 probe し、ネットワーク切替時も TUI apps を残せるようにする
4. 復旧できない場合は再接続し、転送を復元し、転送を再開して IDE ファイルを再オープン

Pipeline: `queued → snapshot → grace-period → ssh-connect → await-terminal → restore-forwards → resume-transfers → restore-ide → verify → done`

### SSH 接続プールとノードルーティング

- デフォルトでは 1 つの物理 SSH connection をターミナル、SFTP、ポート転送、IDE が共有し、必要に応じてターミナルは専用 connection を使える
- UI は `nodeId` でコマンドを出し、`NodeRouter` がアクティブな `connectionId` をアトミックに解決
- `NodeRuntimeStore` はノードの実行時状態とトポロジースナップショットを保持し、workspace の helper が `session_tree.json` に書き出す。起動時には実行中の handle が再構築される
- ジャンプホスト障害は下流ノードへ `link_down` を連鎖的に伝播

### Taim Copilot AI

Taim Copilot は BYOK 優先のまま、コンテキスト構築はプロセス内で行います。

- プロバイダー: OpenAI、Anthropic、Gemini、Ollama、任意の OpenAI 互換エンドポイント
- MCP: stdio / SSE トランスポート、ツールの検出と呼び出し
- RAG: BM25 全文検索、HNSW ベクトル索引、Reciprocal Rank Fusion、CJK バイグラムトークナイザー
- プロバイダーへ送るメッセージは認証情報パターンをマスクし、ワークスペースのコンテキストと操作はユーザーが管理します
- API キーは OS のキーチェーンに保存し、構造化ログとデスクトップコアのメッセージ対象から明示的に除外します

### GPUI デスクトップシェル

UI は GPUI で直接描画され、DOM/CSS/JavaScript rendering pipeline はありません。

- ワークスペースタブの種類: local terminal、SSH、Telnet、Serial、RDP、VNC、SFTP、IDE、Forwards、Settings、Plugin、Topology など
- draggable dividers 付き binary pane tree、terminal tab ごとに最大 4 panes
- Command palette、global key bindings、sidebars は GPUI primitives
- 即時モード描画はシリアライズの往復なしで Rust の状態変化に反応

### ターミナル状態と描画

ターミナル描画はまず Rust の状態としてモデル化され、その後 GPUI が描画します。

- PTY 出力は `TerminalState` に入り、scrollback、cursor、selection、marks、検索状態は Rust 側に保持されます
- 描画ポリシーは Boost、Normal、Idle の間で切り替えられ、ブラウザーイベントループの協調を待ちません
- Sixel と Kitty graphics は DOM nodes や canvas overlays ではなく、terminal-owned assets として追跡されます
- 分割ペインは同じワークスペース状態モデルを共有し、タブ復元と再接続でターミナル構成をまとめてスナップショットできます

### SFTP と IDE ワークスペース

リモートファイルは分離された付属機能ではなく、同じノードワークスペースの一部です。

- SFTP sessions は `NodeRouter` と接続 generation で解決され、再接続では有効な session を再取得できますが、古い generation の操作を新しい接続へ暗黙に差し替えません
- 転送キューは表示中のファイルペインから独立して方向、進捗、再試行状態、速度制限を追跡します
- IDE タブは未保存バッファ、リモートパス、競合状態、復元メタデータをまとめて保持します
- Backend が対応する場合、remote writes は staged/atomic behavior を使い、通常の edit flow に partial writes を出しにくくします

### プラグイン、CLI、診断

拡張機能とサポート機能は、Rust が所有する明確な境界内で動作します。

- Plugins は manifest-only、WASM、通常のプロセスの実行経路をサポートします。WASM は組み込みの Wasmtime/WASI ランタイムを使い、プロセス型は OS サンドボックスのないローカルプロセスです。
- CLI はドメイン crate に直接リンクし、doctor、settings、connections、転送、ポータブルバンドル、バックアップ、レポートを扱います
- 診断は秘密を含む生ペイロードではなく、件数、パス、機能フラグ、マスク済みヒントを優先します
- 状態を変更する CLI 処理はドライラン計画、`--yes` 保護、ロールバック用バックアップを使います

### ポート転送 — ロックフリー I/O

- Local `-L`、Remote `-R`、Dynamic SOCKS5 `-D`
- 単一の `ssh_io` task が各 SSH Channel を所有し、`Arc<Mutex<Channel>>` を避ける
- 再接続 auto-restore、停止報告、アイドルタイムアウト

### trzsz — 帯域内ファイル転送

trzsz は引き続き terminal stream を使い、追加 port や remote agent は不要です。

- 既存 terminal stream 経由の upload/download
- ProxyJump chains 越しに動作
- Native file pickers により browser memory limits を回避
- 双方向 transfer、directory support、configurable limits

### `.taim` 暗号化エクスポート

- **ChaCha20-Poly1305 AEAD** authenticated encryption
- **Argon2id KDF**: 256 MB memory cost、4 iterations により GPU brute-force cost を上げる
- connections、転送、settings、クイックコマンド、プラグイン設定、ポータブルシークレットを含む

</details>


---

## ソースから実行

**要件:** Rust ツールチェーン（Edition 2024）と、GPUI を実行できるデスクトップ環境。

```sh
cargo run
TAIM_RENDER_PROFILE=compatibility cargo run
./scripts/build/build-cli.sh
./scripts/build/build-agent.sh
```

### 全体の構成

デスクトップ版では、画面表示、端末セッション、SSH が同じ Rust プロセスで動作します。オプションのリモートエージェントと各 OS の補助プログラムは別プロセスです。PTY や SSH の出力は端末エミュレーターが処理し、GPUI が描画します。ブラウザー版は同じエミュレーター、描画部品、ワークスペースの外枠を使い、通信はブラウザー側で受け持ちます。

`NodeRouter` は DashMap ベースの `SshConnectionRegistry` から接続を配布します。個別接続を選ぶターミナルを除き、ターミナル、SFTP、転送、エディターはサーバーごとに接続を共有します。状態は `connecting → active → idle → link_down → reconnecting` です。踏み台障害時は配下サーバーが `link_down` になり、転送ルールはそれぞれリスナーを持ちます。再接続後は SFTP セッションを取得し直し、旧接続の操作を新接続へ黙って移しません。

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

関連資料（英語）：[開発ガイド](../../docs/development/README.md)、[crate マップ](../../docs/development/crate-map.md)、[アーキテクチャー](../../docs/user-guide/en/architecture.md)。

---

Nix を使う場合は `nix build .#taim`、`nix run .`、`nix develop` を使えます。

---

## CLI

ヘッドレスの `taim` CLI はアプリを起動せずに利用でき、自動化、CI、診断に役立ちます。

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

### コマンドラインツール

**設定 → 一般 → CLI Companion** から `taim` を導入します。アプリと設定を共有し、ウィンドウなしの検証、スクリプト、バックアップやシェルからのタブ起動に使えます。変更コマンドは `--dry-run` で計画を確認でき、`--yes` 指定時のみ適用され、ロールバック用バックアップを保持します。

```bash
taim terminal --cwd ~/project
taim doctor --strict
taim connections search prod
taim forwards list --format json
taim oxide export ./profile.taim --connection prod --password-stdin
```

Bash、Zsh、Fish、PowerShell、Elvish の補完に対応。全コマンドは [CLI ガイド（英語）](../../docs/user-guide/en/cli.md) を参照してください。

---

<a id="install"></a>

---

## 技術スタック

| レイヤー | 技術 | 補足 |
|---|---|---|
| UI | GPUI (Zed) | GPU 対応の即時モード、純 Rust |
| ランタイム | Tokio + DashMap | 非同期処理と並行マップ |
| SSH | russh (`ring`) | SSH スタックは OpenSSL/libssh2 に非依存、SSH Agent 対応 |
| ターミナル | portable-pty + alacritty_terminal | ローカル PTY、端末エミュレーション、Sixel/Kitty グラフィックス |
| プラグイン | Wasmtime/WASI とプロセス | manifest-only、制御された WASM host 呼び出し、明示的な信頼が必要なローカルプロセス |
| AI と検索 | SSE + BM25 + HNSW | プロバイダー配信、CJK バイグラム、RRF 統合 |
| エディター | tree-sitter（構文）、独自バッファー | 多言語対応、SFTP 対応 |
| 暗号化 | ChaCha20-Poly1305 + Argon2id | AEAD + メモリハード KDF（256 MB） |
| i18n | oxideterm-i18n | 組み込みローダー、11 の同梱ロケール |

---

## セキュリティ

| Concern | Implementation |
|---|---|
| 保存済み認証情報 | macOS Keychain / Windows Credential Manager / libsecret |
| メモリ上の秘密情報 | 秘密情報を保持する型と一時バッファは、対応する所有権境界で `zeroize` / `Zeroizing` を使用 |
| 診断 | サポート出力は秘密情報を含むデータより、構造化メタデータとマスク済み情報を優先 |
| AI コンテキスト | プロバイダーへ送るメッセージは認証情報パターンをマスクし、ワークスペースのコンテキストと操作はユーザーが管理 |
| `.taim` | ChaCha20-Poly1305 + Argon2id |
| CLI 書き込み | ドライラン計画、`--yes` 保護、ロールバック用バックアップ |
| ホスト鍵 | `~/.ssh/known_hosts` を使う TOFU、予期しない変更は拒否 |
| プラグイン | manifest-only、制御された WASM host API、または信頼が必要なローカルプロセス |

## プライバシーとセキュリティー

- パスワードと鍵は OS のキーチェーン（macOS Keychain、Windows Credential Manager、Linux の libsecret）に保存し、AI キーはログに残しません。
- メモリー内の秘密情報は解放時に zeroize で消去します。
- ホスト鍵は初回信頼後に `~/.ssh/known_hosts` と照合し、変更された鍵を拒否します。
- AI に送信するテキストには、先に認証情報のマスキングを適用します。
- セッション録画は標準で無効です。端末上で暗号化し、クラウド同期から除外し、キー入力を記録しません。
- 通知と監査は標準で無効です。有効時もデータは端末内に留まり、機密部分を暗号化し、Taim 内の操作のみを対象にします。
- `.taim` は ChaCha20-Poly1305 と Argon2id 派生鍵（256 MB、4 回）で暗号化します。

---

<a id="build-from-source"></a>

---

## 適法な利用に関する注意

Taim は、追加のライセンス制限を設けず GPL-3.0-only の下で提供されます。利用にあたっては、自ら所有するか明示的なアクセス許可を得ているシステム、ネットワーク、デバイスだけにアクセスし、適用法令を遵守してください。不正アクセス、サービス妨害、アクセス制御の回避に Taim を使用しないでください。

---

## コントリビューション

コード、ドキュメント、翻訳、プラグイン、テスト、不具合報告への貢献を歓迎します。大きな変更や範囲が明確な修正は Issue で相談してください。

```sh
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
```


---

## サポートとメンテナンス

再現手順とマスク済み診断を含むバグ報告と回帰を優先します。機能リクエストは範囲、安全性、Taim のリモートサーバー向けワークスペースという方向性との整合性に基づいて検討します。

<p align="center">
  <a href="https://github.com/AnalyseDeCircuit/oxideterm/stargazers">
    <img src="https://img.shields.io/github/stars/AnalyseDeCircuit/oxideterm?style=social" alt="GitHub stars">
  </a>
</p>

Taim が役立ったなら、GitHub のスター、問題の再現報告、翻訳の修正、プラグインがプロジェクトの継続を支えます。


---

## リンク

- [LINUX DO](https://linux.do/)


---

## ライセンス

**GPL-3.0-only**。詳細な第三者ライセンス情報は [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md) に、追加の通知は [`NOTICE`](../../NOTICE) に記載しています。

---

## 謝辞

`russh`、`GPUI`、`alacritty_terminal`、`portable-pty`、`wasmtime`、`tree-sitter` に感謝します。
