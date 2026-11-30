<h1 align="center">⚡ Taim</h1>

<p align="center">
  <strong>원격 서버를 위한 AI 기반 네이티브 운영 워크스페이스 — 순수 Rust 네이티브 앱</strong>
  <br>
  SSH, Mosh, Telnet, 시리얼, RDP/VNC, SFTP, 포트 포워딩, 경량 편집을 하나의 네이티브 워크스페이스에.
  <br>
  GPU 직접 렌더링. 무료, 계정 불필요.
  <br>
  <strong>Electron 미사용. WebView 번들 없음. 텔레메트리 없음. 구독 없음. BYOK 우선. OpenSSL/libssh2 없는 순수 Rust SSH.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-2.0.30-blue" alt="Version">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="Platform">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="License">
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange" alt="Rust 2024">
  <img src="https://img.shields.io/badge/ui-GPUI-green" alt="GPUI">
</p>

<p align="center">
  <sub>오픈 소스, 로컬 우선, GPUI 기반 GPU 렌더링.</sub>
</p>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.zh-Hans.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.es.md">Español</a> | <a href="README.it.md">Italiano</a> | <a href="README.pt-BR.md">Português</a> | <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <img src="../../docs/media/taim-native-hero.png" alt="Taim 기능 개요" width="920">
</p>

[![다운로드 수](https://img.shields.io/github/downloads/AnalyseDeCircuit/oxideterm/total)](https://github.com/AnalyseDeCircuit/oxideterm/releases)

[**다운로드**](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest) ·
[**문서**](https://oxideterm.app) ·
[**변경 이력**](../../.github/release-notes/stable-changelog.md) ·
[**문제 보고**](https://github.com/AnalyseDeCircuit/oxideterm/issues) ·
[**위챗 사용자 모임**](https://github.com/AnalyseDeCircuit/oxideterm/issues/752) ·
[**LINUX DO 커뮤니티**](https://linux.do/)

> **Note — Taim is a fork.** This project is distributed by **Lytton** (China) as an independent product named **Taim**. It is derived from the upstream open-source project **OxideTerm** (original author **AnalyseDeCircuit**), licensed under **GPL-3.0-only**. The GPL-3.0 license text continues to govern every copy of this distribution. See [`LEGAL.md`](../../LEGAL.md) for the user-facing legal notice and see [`FORK.md`](../../FORK.md) for the project-level fork manifest covering upstream attribution, downstream redistribution obligations, trademarks, and issue triage. The upstream repository is at <https://github.com/AnalyseDeCircuit/OxideTerm>; Taim source is published at <https://gitee.com/lyttonlee/taim-app>.

---

## Taim란

Taim는 SSH와 원격 운영을 위한 오픈 소스 작업 공간입니다. 터미널, 파일, 포트 포워딩, 호스트 도구, 원격 데스크톱을 한곳에서 다룹니다.

**할 수 있는 작업:**

- SSH, Mosh, Telnet, 시리얼, RDP/VNC, SFTP, 포트 포워딩, 로컬 셸, 가벼운 편집을 하나의 작업 공간에서 관리
- Grace Period 재연결로 짧은 네트워크 중단 중에도 원격 작업 유지
- 자체 AI 공급자를 통해 Taim Copilot에 활성 세션 점검과 승인된 작업 공간 작업 실행 요청

연결 정보와 운영 데이터는 사용자가 관리합니다. Taim Copilot는 사용자의 AI 공급자를 사용하며 계정이 필요하지 않습니다.

---

<details>
<summary><b>Taim 1.x와 메모리 비교</b></summary>

Tauri(1.x)에서 네이티브 GPUI(2.0)로 전환하기 전후의 유휴 메모리입니다. 1.x 수치는 WebView 프로세스를 포함합니다.

| 플랫폼 | 1.x(Tauri) | 2.0(네이티브) | 감소율 |
|---|---:|---:|---:|
| macOS | 318.7 MB | 81.3 MB | 74% |
| Windows | 182.4 MB | 23.5 MB | 87% |

![시스템 프로세스 모니터에서 비교한 Taim 1.x와 2.0의 유휴 메모리](../../docs/screenshots/oxideterm-memory-comparison.png)

</details>

---

## 왜 Taim인가?

- SSH, Telnet, 시리얼, RDP/VNC, SFTP, 포트 포워딩, 로컬 셸을 하나의 데스크톱 앱에 통합
- 짧은 네트워크 중단을 견디는 Grace Period 재연결
- 자체 AI 자격 증명과 승인된 작업을 사용하는 Taim Copilot
- Electron과 번들 브라우저 런타임이 없는 GPUI 인터페이스


---

## 스크린샷

아래 스크린샷은 Taim의 터미널, 파일, 편집, 포워딩 흐름을 보여 줍니다.

스크린샷에 표시된 연결, 수신 대기 포트, 파일, 편집기 내용은 모두 예시입니다.

### 시작 화면

시작 화면에서 저장된 연결에 다시 접속하거나, 로컬 터미널을 열거나, 연결을 가져올 수 있습니다.

![저장된 연결과 빠른 작업을 보여 주는 Taim 시작 화면](../../docs/screenshots/welcome.png)

### 혼합 작업 공간

SSH 터미널, 로컬 터미널, Markdown 노트와 SFTP를 하나의 탭에 배치할 수 있습니다. 로컬 컴퓨터와 여러 서버의 페이지를 최대 16개 창으로 자유롭게 조합할 수 있습니다.

![SSH, 로컬 터미널, 노트와 SFTP를 조합한 4분할 작업 공간](../../docs/screenshots/mixed-workspace.png)

### 세션 관리자

저장된 연결을 그룹으로 정리하고 SSH 설정이나 다른 클라이언트에서 가져올 수 있습니다.

![데모 연결을 그룹별로 표시하는 세션 관리자](../../docs/screenshots/session-manager.png)

### 터미널

SSH 세션 화면입니다. 사이드바에서 이 서버의 추가 터미널, SFTP, IDE, 포트 포워딩을 열 수 있습니다.

![컬러 출력과 사이드바의 연결 작업을 보여 주는 SSH 터미널](../../docs/screenshots/terminal/SSHTERMINAL.png)

### 파일

로컬 및 원격 폴더를 나란히 표시하고 아래에 전송 대기열을 둡니다.

![전송 대기열이 있는 2분할 SFTP 파일 관리자](../../docs/screenshots/sftp/sftp.png)

### IDE

원격 프로젝트를 열고 탭에서 파일을 편집합니다.

![내장 IDE에서 열린 원격 프로젝트](../../docs/screenshots/miniIDE/miniide.png)

### 포트 포워딩

서버에서 수신 중인 포트를 찾아 클릭 한 번으로 포워딩합니다. Jupyter 같은 도구에는 빠른 포워딩도 사용할 수 있습니다.

![빠른 포워딩과 서버의 수신 대기 포트 목록을 보여 주는 포트 포워딩 화면](../../docs/screenshots/PORTFORWARD/PORTFORWARD.png)

### 원격 데스크톱

작업 공간 탭에서 RDP 데스크톱을 엽니다. 하단에서 화면 크기를 조절하거나 다시 연결할 수 있습니다.

![Taim 작업 공간에서 열린 RDP 데스크톱](../../docs/screenshots/rdp-desktop.png)

### 플러그인 관리자

설치된 플러그인을 관리하고 마켓플레이스를 둘러볼 수 있습니다.

![설치된 플러그인 목록과 범주 필터가 있는 플러그인 관리자](../../docs/screenshots/plugin-manager.png)

### 클라우드 동기화

자체 서버에서 암호화 동기화의 상태와 기록을 확인할 수 있습니다.

![예시 버전 정보와 최근 활동을 보여 주는 클라우드 동기화 화면](../../docs/screenshots/cloud-sync.png)

<details>
<summary><b>Docker 컨테이너 안의 파일을 편집하는 방법 보기</b></summary>

![Taim에서 Docker 컨테이너 안의 파일을 편집하고 저장하는 모습](../../docs/media/container-file-edit.gif)

</details>


---

## 원격 운영을 위한 설계

Taim는 연결, 파일, 포워딩, 호스트 도구, 자동화, AI 컨텍스트를 하나의 Rust 작업 공간에 둡니다. 도구는 같은 서버 ID와 세션 수명 주기를 공유합니다.

| 항목 | 번들 브라우저 방식 | Taim |
|---|---|---|
| **렌더링** | 브라우저 엔진과 웹 레이아웃 | GPU 표면의 GPUI |
| **터미널 데이터 흐름** | WebSocket → JS 이벤트 루프 → xterm.js | Rust 입력 → `TerminalState` 변경 → GPUI 렌더링 |
| **연결 수명 주기** | 프런트엔드와 백엔드 계층에 분산 | 프로세스 내부의 단일 연결 및 재연결 파이프라인 |
| **AI 컨텍스트** | 애플리케이션 브리지를 통해 복사 | 사용자 승인 아래 활성 작업 공간에서 구성 |
| **플러그인 런타임** | 브라우저 스크립트 환경 | manifest-only, 기능 제한 WASM, 명시적 신뢰가 필요한 프로세스 경로 |
| **CLI** | 데스크톱 앱 실행이 필요 | Crate에 직접 연결한 독립 바이너리 |
| **런타임 경계** | 데스크톱 래퍼와 브라우저 런타임 | 번들 브라우저 런타임 없는 네이티브 프로세스 |


---

## 기능

| 범주 | 기능 |
|---|---|
| **세션 관리와 가져오기** | 저장된 연결을 검색·정렬·그룹화하고 중첩 그룹, 태그, 색상, 아이콘, 메모를 사용할 수 있습니다. `~/.ssh/config`(`Match`, `ProxyJump`, `RemoteCommand` 포함) 및 SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell, XTerminal에서 미리 보기로 가져올 수 있으며, 가져온 호스트는 설정 파일에 맞춰 갱신됩니다. 저장된 연결은 다시 내보낼 수 있습니다 |
| **포터블 버전과 설치 경로** | Windows는 x64/ARM64 설치 프로그램과 포터블 `.zip`, macOS는 DMG와 app 아카이브, Linux는 AppImage·`.deb`·`.rpm`을 제공합니다. 릴리스 자산에는 서명과 검증용 `sha256sums.txt`가 포함되며, Nix에서는 `nix build .#taim`을 쓸 수 있습니다 |
| **명령줄과 완성** | 여러 줄 입력, 기록, 내장 및 사용자 정의 완성, 고정 가능한 그룹을 갖춘 빠른 명령, 종료 상태를 유지하는 명령 접기를 지원하는 하단 명령줄 |
| **터미널 및 연결** | 로컬 셸, SSH, Mosh, Telnet, 시리얼, 분할 창, 자유 입력 모드, 구성 가능한 세션 로그, 창 레이아웃 및 드래그 가능한 구분선을 갖춘 네이티브 tmux -CC 제어 모드, 이름이 지정된 브로드캐스트 그룹, 여러 대상에 대한 고급 명령 전송, 멀티홉, 안정적인 재연결 |
| **파일 및 원격 편집** | SFTP, 전송 대기열, 즐겨찾기, 안전한 쓰기, 프로젝트 트리, 탭 편집 |
| **포워딩 및 네트워크** | 로컬·원격·동적 SOCKS5 포워딩, 저장된 규칙, 소켓 디버깅 |
| **호스트 운영 및 원격 데스크톱** | 모니터링, 프로세스, 서비스, 로그, 포트, 작업, 디스크, 패키지, 컨테이너, tmux, RDP, VNC |
| **Taim Copilot 및 자동화** | 자체 AI 공급자, MCP, 로컬 RAG, Agent Skills, 공급자별 추론 제어, 승인된 작업, 암호화 동기화, CLI |
| **확장 및 개인화** | manifest-only, WASM, 프로세스 플러그인, 사용자 탭, 빠른 명령, 테마, 배경, 단축키, 11개 언어 |

---

## 기능 상세

*(플러그인)* 표시가 있는 기능은 앱의 플러그인 마켓에서 설치합니다.

### 작업 공간

- 저장된 연결 검색, 정렬, 그룹화, 가져오기/내보내기와 중첩 그룹, 태그, 색상, 아이콘, 메모를 제공하는 세션 관리자
- `Match` 블록, `ProxyJump` 체인, `RemoteCommand`를 포함한 `~/.ssh/config` 가져오기 및 가져온 호스트 정보 갱신
- SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell, XTerminal (SSH)에서 저장 전 미리보기를 거쳐 가져오기
- 전체 탭, 전역 페이지, 로컬 터미널 또는 서버별 필터; 숨겨진 세션도 계속 실행
- 탭당 최대 16개 창에 터미널, SFTP, IDE, 포워딩, 메모, 설정, 원격 데스크톱 혼합 배치
- 세션을 끊지 않고 탭을 별도 창으로 이동하거나 다시 합치기
- 열린 터미널 2–16개를 재연결 없이 격자로 배치
- 작업 및 저장 연결용 명령 팔레트와 한 페이지에 집중하는 Zen 모드
- 셸, 시작 디렉터리, 아이콘을 지정하는 로컬 터미널 프로필
- 시작 시 작업 공간, 창 크기, 전체 화면 상태 및 모니터 위치 복원

### 터미널

- Unix 셸, 명령 프롬프트, Windows PowerShell, PowerShell Core, Git Bash, Nushell 자동 감지
- 드래그 가능한 구분선으로 분할; 새 로컬 창은 작업 디렉터리 상속
- 정규식, 대소문자 구분, 여러 줄 검색과 창별 독립 검색 상태
- Bash, Zsh, Fish, Nushell, PowerShell 통합: 디렉터리, 종료 코드, 명령 표시 추적 및 앱에서 원격 설치
- 완료된 명령 출력을 접고 종료 상태 유지
- 여러 줄 입력, 기록, 기본 및 사용자 지정 명령 자동 완성, 빠른 명령을 지원하는 명령 모음
- 유사 일치 기록 제안과 선택적인 연결별 영구 기록
- 마우스로 현재 명령을 편집하는 자유 입력 모드
- 여러 줄 붙여넣기를 보내기 전 편집, 실행 취소 및 코드 블록 구분자 제거
- 텍스트나 정규식 출력 트리거로 입력 전송, 빠른 명령 실행, 프로그램 시작, 결과를 클릭 가능한 작업으로 전환
- 오류, Git 상태, 권한, 주소, 날짜 등 색 없는 출력에 의미별 색상 적용; 키워드 및 정규식 강조
- 클릭 가능한 URL/파일 경로, 밀리초 단위 줄별 타임스탬프, 탭의 읽지 않은 출력 표시
- Sixel/Kitty 그래픽 및 Kitty 애니메이션
- 창 배치와 드래그 가능한 구분선을 갖춘 네이티브 `tmux -CC` 제어 모드
- 여러 터미널에 입력을 보내는 동기화 그룹과 속도, 간격, 반복을 지정하는 텍스트/16진 명령 전송기
- 빠른 명령의 그룹, 고정, 텍스트/선택/비밀 매개변수 및 호스트별 표시 규칙
- 파일명 템플릿, 크기/보관 기간 제한, 선택적 ANSI가 있는 세션 로그; `.cast` 녹화 및 내장 재생기
- 로컬 및 지원되는 SSH 세션에서 Vim, Neovim, Emacs 선택 영역 복사, 잘라내기, 붙여넣기
- 연결별 Backspace/Delete 시퀀스와 텍스트 인코딩

### 연결

- 비밀번호, 개인 키, OpenSSH 인증서, 관리 키, SSH 에이전트, 키보드 대화형 인증, Kerberos 로그인
- SSH 에이전트 감지 또는 사용자 지정 엔드포인트(macOS/Linux의 `SSH_AUTH_SOCK`, Windows의 `\\.\pipe\openssh-ssh-agent`) 및 에이전트 포워딩
- Ed25519/RSA/ECDSA 키, ChaCha20-Poly1305/AES-GCM, 알고리즘 순서 조정 및 구형 서버 호환 옵션
- 서버나 각 점프 호스트에서 일치하는 인증 요청에 TOTP 생성 및 자동 입력
- PIN 및 터치 요청을 사용하는 FIDO 보안 키(`ed25519-sk`, `ecdsa-sk`) *(플러그인)*
- 홉별 독립 인증을 사용하는 점프 호스트 체인, HTTP CONNECT/SOCKS5 프록시, ProxyCommand
- 유예 기간 재연결로 새 연결에서 포워딩 복원, 전송 재개, 편집기 파일 다시 열기
- 서버별 공유 연결 또는 새 터미널마다 개별 인증
- 신뢰/비신뢰 X11 포워딩
- 저장 없는 임시 연결 및 앱을 여는 `ssh://`, `telnet://`, `mosh://`, `rdp://`, `vnc://` 링크
- 적응형 로컬 에코 예측을 사용하는 Mosh *(플러그인)*
- 옵션 협상, 프록시 라우팅, 줄 끝 설정을 지원하는 Telnet
- 시리얼 전송 속도, 데이터 비트, 패리티, 정지 비트, 흐름 제어, 16진 입출력, Break/DTR/RTS
- Nordic UART Service 또는 사용자 지정 GATT 특성 기반 Bluetooth LE 터미널

### 파일 및 전송

- 즐겨찾기, 경로 완성, 목록/트리 보기가 있는 로컬/원격 2분할 파일 관리자
- 연결별로 짝지어 저장하는 로컬/원격 경로 북마크
- 병렬 전송, 속도 제한, 남은 시간, 일시 중지, 재개 및 재시도; 중단된 SFTP 전송은 재시작 후 일시 중지 상태로 복원
- 충돌 시 덮어쓰기, 건너뛰기, 이름 변경을 파일 하나 또는 전체에 적용
- SFTP 하위 시스템이 없는 호스트에서 SCP로 자동 전환
- 독립 SFTP 연결 및 앱을 통한 서버 간 중계 전송
- FTP 및 명시적 FTPS
- SSH 터미널에 파일을 끌어 놓아 현재 디렉터리에 업로드
- 원격 셸의 `trz`/`tsz`(trzsz), `rz`/`sz`(ZMODEM)와 시리얼의 XMODEM/YMODEM/ZMODEM
- 텍스트, 코드, Markdown, 이미지, 오디오, 비디오, 16진 데이터, 글꼴 미리보기
- PDF, SQLite, 인증서 및 바이너리 뷰어 *(플러그인)*
- 터미널에서 같은 SFTP 디렉터리로 이동하거나 SFTP 경로를 터미널로 보내기

### 편집기 및 IDE

- SFTP, 일반 셸 명령 또는 심볼 인덱스, 완성, 파일 감시를 추가하는 원격 에이전트 기반 IDE
- 유휴 터미널을 같은 사용자, 컨테이너, 디렉터리의 IDE로 변환
- 탭, 다중 선택 프로젝트 트리, 프로젝트 검색, 정규식/캡처 그룹 찾기 및 바꾸기
- 최대 100 MiB 파일, 인코딩/BOM/줄 끝 보존
- 충돌 처리와 탭 전환 시 선택적 자동 저장을 제공하는 안전한 저장
- 재시작 후 열린 파일과 저장하지 않은 변경 복원
- Git 브랜치, worktree, 스테이징, 기록, 앞선/뒤처진 커밋 수, 병합/리베이스 상태 보기
- 프로젝트 작업 감지 및 실행
- 내장 15개 언어와 추가 20개 이상 언어 플러그인의 구문 강조 *(플러그인)*
- 표, 수식, 각주가 있는 Markdown 미리보기

### 포트 포워딩 및 네트워크

- 로컬/원격/동적 SOCKS5 포워딩과 연결 시 시작할 수 있는 저장 규칙
- 수신 중인 서버 포트 감지 및 원클릭 포워딩
- 터미널 없는 독립 SSH 터널, 선택적으로 앱 시작 시 실행
- 재연결 후 포워딩 복원; 수동 중지 규칙은 중지 유지
- 앱 전체 프록시와 기업 CA를 포함한 시스템 신뢰 인증서를 사용하는 네트워크 요청
- 연결 토폴로지 및 임시 소켓 디버깅

### 원격 데스크톱

- 키보드, 마우스, 클립보드, 배율, 재연결을 지원하는 RDP/VNC *(플러그인)*
- 다중 모니터와 네트워크 품질 프로필을 갖춘 RDP *(플러그인)*
- VeNCrypt TLS 기반 VNC *(플러그인)*
- SSH 점프 호스트를 통한 RDP/VNC *(플러그인)*
- 내장 뷰어에서 WSLg 앱 실행(Windows)

### 호스트 도구

- 로컬 컴퓨터 및 모든 SSH 서버 지원
- CPU, 메모리, 스왑, 디스크, 네트워크, 부하, 지연 시간과 추세 그래프
- 프로세스(신호, 중지/계속, nice), 서비스(systemd, launchd, BSD, Windows), 예약 작업, 패키지; Windows winget 업그레이드 및 제거
- 프리셋/추적 모드 로그, 외부 노출 표시가 있는 수신 포트, 공간 부족 경고가 있는 파일 시스템
- Docker 컨테이너의 상태, 포트, 시작, 중지, 재시작, 로그
- NVIDIA, AMD ROCm, Hygon DCU, Huawei Ascend, Intel XPU, Moore Threads MUSA, Cambricon GPU/NPU 모니터링
- tmux, Zellij, Herdr 세션 연결, 생성, 분할, 이름 변경
- 연결 풀/연결 매트릭스 대시보드 및 터미널 모음의 SSH 지연 시간

### Taim Copilot AI

- OpenAI(Responses API 포함), Anthropic, Gemini, DeepSeek, xAI Grok, Xiaomi MiMo, Ollama 및 OpenAI 호환 엔드포인트, 추론 강도 조절
- 선택한 터미널, 파일, 설정의 문맥과 명령 실행, 대화형 프로그램 조작, 파일 편집 및 전송 도구
- 읽기 전용/기본/승인 불필요 모드, 도구 분류별 권한, 명령 정책 및 파괴적이거나 인증 정보와 관련된 명령 추가 검토
- 이미지 첨부, 대화 분기, 메시지 편집, 후속 질문 대기열
- 병렬 하위 에이전트, 백그라운드 작업, 중단 후 작업 재개
- ACP를 통한 Codex/Claude Code 및 OpenCode, Antigravity, Cursor, Grok Build, GitHub Copilot CLI, Qwen Code, Kimi CLI 실행기 *(플러그인)*
- stdio, Streamable HTTP 또는 기존 SSE로 MCP 서버 연결
- 외부 MCP 제어: 편집기와 다른 AI 도구가 저장 연결을 사용하며, 도구 그룹별 권한 부여 및 철회 가능
- [Agent Skills](../../docs/agent-skills.md)(`SKILL.md`)와 `/skill-name` 자동 완성
- BM25/HNSW 벡터 검색, CJK 토큰화, Mermaid 미리보기를 갖춘 Markdown 노트 지식 기반

### 보안

- 연결을 유지하면서 Touch ID(macOS) 또는 Windows Hello(Windows)로 앱 잠금
- sudo/su 요청에 저장 비밀번호 제안, 로컬/연결/호스트 패턴으로 범위 제한, 2단계 요청용 TOTP 옵션
- 필터, 보관 기간, JSON/CSV 내보내기가 있는 작업 감사
- 암호화된 세션 녹화, 탐색 및 속도 조절 재생
- 플러그인 활성화 전 권한 검토

### 동기화 및 백업

- WebDAV, S3 호환 저장소(Alibaba Cloud OSS 포함), Git 저장소, GitHub Gist, Dropbox, OneDrive, Google Drive, HTTP JSON
- 동기화 대상 선택, 여러 기기 변경 병합, 충돌별 해결
- 롤백 백업 및 중단된 동기화 복구
- 연결, 포워딩, 설정, 빠른 명령, 키를 암호화 `.taim`로 이동; 가져올 때 건너뛰기, 이름 변경, 대체, 병합
- 전용 암호화 키 저장소를 포함한 폴더에서 포터블 실행
- 안정/베타 채널을 통한 앱 내 업데이트

### 개인 설정

- 밝음/어두움/시스템 외관, 앱/터미널별 테마 및 테마 편집기
- 이미지/애니메이션/비디오 배경, 안개/입자/유성/수면 빛무늬 생성 효과와 추가 미디어 팩 *(플러그인)*
- 창 불투명도와 모서리 스타일
- 독립 CJK 글꼴, 합자, 굵기를 지원하는 글꼴 스택과 편집기별 글자 설정
- UI 배율, 커서, 여백, 동작 설정
- 사용자 지정 단축키와 검색 및 재배열 가능한 설정
- 11개 UI 언어, IME 입력, 양방향 텍스트

### 플러그인

| 종류 | 실행 방식 | 접근 범위 |
|---|---|---|
| **매니페스트** | 선언적 확장 | 없음; 코드 실행 없음 |
| **WASM** | Wasmtime/WASI 또는 보조 프로세스 | 허가된 호스트 기능만 |
| **프로세스** | 일반 로컬 프로세스 | 로컬 프로그램과 동일; OS 샌드박스 없음 |

프로세스 플러그인은 신뢰할 수 있는 출처에서만 설치하세요. 1.x 플러그인은 목록에 남아 있어도 2.x에서 실행하지 않습니다.

---

<div align="center">

<a href="../../docs/media/ai-terminal-demo.mp4">
  <img src="../../docs/media/ai-terminal-demo.gif" alt="Taim Copilot가 Taim 안에서 터미널을 여는 데모" width="920">
</a>

*Taim Copilot가 사용자 요청을 따라 Taim 안에서 터미널을 여는 모습입니다.*

</div>

---

## 설치

[최신 릴리스 다운로드](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest)

| OS | x64 | ARM64 |
|---|---|---|
| **macOS** | DMG(Intel) | DMG(Apple Silicon) |
| **Windows** | 설치 프로그램(`.exe`) · 포터블(`.zip`) | 설치 프로그램(`.exe`) · 포터블(`.zip`) |
| **Linux** | AppImage · `.deb` · `.rpm` | AppImage · `.deb` · `.rpm` |

릴리스 페이지에는 포터블 압축 파일, 서명, 검증용 `sha256sums.txt`도 있습니다.

### macOS

DMG로 직접 설치했을 때 Gatekeeper가 앱 실행을 차단하면 격리 속성을 제거하세요.

```bash
xattr -cr /Applications/Taim.app
```

### Windows

`.exe` 설치 프로그램을 직접 실행했을 때 SmartScreen 경고가 표시되면 **추가 정보 → 실행**을 선택하세요.

### Linux

```bash
# AppImage
chmod +x Taim_*_linux_*.AppImage && ./Taim_*_linux_*.AppImage

# Debian / Ubuntu
sudo dpkg -i Taim_*_linux_*.deb && sudo apt-get install -f

# Fedora / RHEL-compatible
sudo dnf install ./Taim_*_linux_*.rpm

```

### 창이 그려지지 않는 경우

환경에 `TAIM_RENDER_PROFILE=compatibility`를 설정하고 Taim을 다시 시작하세요.

### 시작하기

1. **세션 관리자**에서 서버를 추가하거나 `~/.ssh/config`에서 가져옵니다.
2. 연결하여 터미널을 엽니다.
3. 같은 서버에서 SFTP, 포트 포워딩 또는 IDE를 엽니다.
4. Taim Copilot는 **설정**에서 AI 제공업체를 추가하면 사용할 수 있습니다.

---

소스에서 빌드하려면 아래의 “소스에서 실행” 섹션을 계속 읽으세요.

---

## 아키텍처

Taim는 터미널, SSH, Telnet, RDP, VNC, SFTP, 포워딩, IDE, AI, 플러그인, CLI를 하나의 Rust 아키텍처에 통합합니다. 기술 세부 사항은 아래에 설명합니다.

<details>
<summary><strong>아키텍처, SSH 내부, GPUI 셸, 재연결, AI, 플러그인 등</strong></summary>
<br>

### 아키텍처 — 프로세스 내부 코어, WebView 브리지 없음

```text
GPUI 렌더링 루프
  WorkspaceApp / 탭 화면 / GPUI 뷰
        │ in-process Arc<> / async
도메인 Crate
  NodeRouter → SshConnectionRegistry
  TerminalState ← SSH PTY channel
  SftpSession / ForwardingRuntime / IdeWorkspace
  Ai/ACP Entities / CloudSync / Plugin Runtimes
```

UI와 SSH/터미널 백엔드 사이에는 직렬화 경계가 없습니다. 터미널 바이트는 `TerminalState`를 직접 변경하고 GPUI는 상태를 읽어 GPU 그리기 명령을 발행합니다.

### 순수 Rust SSH — russh (ring)

- **SSH 스택에 OpenSSL/libssh2 없음** — SSH 암호화는 `ring`으로 제공
- 전체 SSH2: 키 교환, 채널, SFTP 서브시스템, 포트 포워딩
- ChaCha20-Poly1305 / AES-GCM, Ed25519/RSA/ECDSA 키
- SSH Agent: Unix (`SSH_AUTH_SOCK`)와 Windows (`\\.\pipe\openssh-ssh-agent`)
- 각 홉에서 독립적으로 인증하는 다중 홉 ProxyJump

### Grace Period 기반 스마트 재연결

1. JavaScript timer throttling 없이 SSH keepalive timeout 감지
2. 터미널 패널, SFTP 전송, 포워딩, IDE 파일 스냅샷
3. Grace Period 동안 기존 연결을 30초 probe하여 네트워크 전환 시 TUI apps가 살아남을 수 있게 함
4. 복구 실패 시 재연결, 포워딩 복원, 전송 재개, IDE 파일 재오픈

Pipeline: `queued → snapshot → grace-period → ssh-connect → await-terminal → restore-포워딩 → resume-transfers → restore-ide → verify → done`

### SSH 연결 풀 및 노드 라우팅

- 기본 모드에서는 하나의 물리 SSH connection이 터미널 패널, SFTP, 포트 포워딩, IDE work를 공유하며, 터미널은 필요할 때 전용 connection을 사용할 수 있음
- 각 연결은 `connecting → active → idle → link_down → reconnecting` 상태를 이동
- UI는 `nodeId`로 command를 보내고 `NodeRouter`가 active `connectionId`를 atomic하게 resolve
- `NodeRuntimeStore`는 노드 런타임 상태와 topology 스냅샷을 보유하며, workspace helper가 이를 `session_tree.json`에 기록하고 시작 시 실제 handle을 다시 구성
- 점프 호스트 장애는 하위 노드에 `link_down` 상태를 연쇄 전파

### Taim Copilot AI

Taim Copilot는 BYOK 우선을 유지하며 컨텍스트 구성은 프로세스 안에서 수행됩니다.

- 제공자: OpenAI, Anthropic, Gemini, Ollama 또는 OpenAI 호환 엔드포인트
- MCP: stdio/SSE 전송, 도구 검색과 호출
- RAG: BM25 전문 검색, HNSW 벡터 인덱스, Reciprocal Rank Fusion, CJK 바이그램 토크나이저
- 제공자에게 보낼 메시지는 자격 증명 패턴을 마스킹하며, 작업 공간 컨텍스트와 작업은 사용자가 제어합니다
- API 키는 OS 키체인에 저장하며 구조화된 로그와 데스크톱 코어 메시지 대상에서 명시적으로 제외합니다

### GPUI 데스크톱 셸

UI는 GPUI로 직접 그려지며 DOM/CSS/JavaScript rendering pipeline이 없습니다.

- 작업 공간 탭 유형: local terminal, SSH, Telnet, Serial, RDP, VNC, SFTP, IDE, Forwards, Settings, Plugin, Topology 등
- draggable dividers를 가진 binary pane tree, terminal tab당 최대 4 panes
- Command palette, global key bindings, sidebars는 GPUI primitives
- 즉시 모드 렌더링은 직렬화 왕복 없이 Rust 상태 변화에 반응

### 터미널 상태와 렌더링

터미널 렌더링은 먼저 Rust 상태로 모델링되고 GPUI가 그립니다.

- PTY 출력은 `TerminalState`로 들어가며 scrollback, cursor, selection, marks, search state는 Rust 안에 유지됩니다
- 렌더링 policy는 Boost, Normal, Idle 사이를 전환할 수 있고 브라우저 이벤트 루프 협조를 기다리지 않습니다
- Sixel과 Kitty graphics는 DOM nodes나 canvas overlays가 아니라 terminal-owned assets로 추적됩니다
- 분할 패널은 같은 작업 공간 상태 모델을 공유하므로 탭 복원과 재연결이 터미널 토폴로지를 함께 스냅샷할 수 있습니다

### SFTP 및 IDE 작업 공간

원격 파일은 분리된 부가 기능이 아니라 같은 노드 작업 공간의 일부입니다.

- SFTP sessions는 `NodeRouter`와 connection generation으로 resolve됩니다. 재연결 시 유효한 session을 다시 얻을 수 있지만, 이전 generation의 작업을 새 connection으로 조용히 교체하지 않습니다
- 전송 대기열은 보이는 파일 창과 독립적으로 방향, 진행률, 재시도 상태, 속도 제한을 추적합니다
- IDE 탭은 수정된 버퍼, 원격 경로, 충돌 상태, 복원 메타데이터를 함께 보관합니다
- Backend가 지원하면 remote writes는 staged/atomic behavior를 사용해 일반 edit flow에서 partial writes를 줄입니다

### 플러그인, CLI, 진단

확장 기능과 지원 기능은 Rust가 소유하는 명확한 경계 안에서 동작합니다.

- 플러그인은 manifest-only, WASM, 일반 프로세스 경로를 지원합니다. WASM은 내장된 Wasmtime/WASI 런타임을 사용하며, 프로세스 플러그인은 운영 체제 샌드박스가 없는 로컬 프로세스입니다.
- CLI는 도메인 crate에 직접 링크되어 doctor, settings, connections, 포워딩, 휴대용 번들, 백업, 보고서를 다룹니다
- 진단은 비밀이 포함된 원시 페이로드보다 개수, 경로, 기능 플래그, 마스킹된 힌트를 우선합니다
- 상태를 변경하는 CLI 흐름은 dry-run 계획, `--yes` 보호, 롤백 백업을 사용합니다

### 포트 포워딩 — 잠금 없는 I/O

- Local `-L`, Remote `-R`, Dynamic SOCKS5 `-D`
- 하나의 `ssh_io` task가 각 SSH Channel을 소유하여 `Arc<Mutex<Channel>>` 회피
- 재연결 auto-restore, 종료 보고, 유휴 시간 초과

### trzsz — 대역 내 파일 전송

trzsz는 계속 terminal stream을 사용하며 extra port나 remote agent가 필요 없습니다.

- 기존 terminal stream을 통한 upload/download
- ProxyJump chains를 통과해 동작
- Native file pickers로 browser memory limits 회피
- bidirectional transfer, directory support, configurable limits

### `.taim` 암호화 내보내기

- **ChaCha20-Poly1305 AEAD** authenticated encryption
- **Argon2id KDF**: 256 MB memory cost, 4 iterations로 GPU brute-force cost 증가
- connections, 포워딩, settings, quick commands, 플러그인 설정, 휴대용 비밀 포함

</details>


---

## 소스에서 실행

**요구 사항:** Rust 툴체인(Edition 2024) 및 GPUI를 실행할 수 있는 데스크톱 환경.

```sh
cargo run
TAIM_RENDER_PROFILE=compatibility cargo run
./scripts/build/build-cli.sh
./scripts/build/build-agent.sh
```

### 전체 구조

데스크톱에서는 화면, 터미널 세션, SSH가 하나의 Rust 프로세스에서 실행됩니다. 선택 사항인 원격 에이전트와 플랫폼 보조 프로그램은 별도 프로세스에서 실행됩니다. 터미널 에뮬레이터가 PTY 또는 SSH 출력을 처리하면 GPUI가 화면에 그립니다. 브라우저 버전은 에뮬레이터와 그리기 영역, 작업 공간의 기본 틀을 공유하고 통신은 별도로 처리합니다.

`NodeRouter`는 DashMap 기반 풀 `SshConnectionRegistry`에서 연결을 제공합니다. 자체 연결로 설정된 터미널을 제외하고 터미널, SFTP, 포워딩, 편집기는 서버별 연결 하나를 공유합니다. 상태는 `connecting → active → idle → link_down → reconnecting`입니다. 점프 호스트가 실패하면 하위 서버는 `link_down`이 됩니다. 포워딩 규칙마다 리스너가 있으며, 재연결 후 SFTP 세션은 새로 취득하고 이전 연결의 작업을 몰래 옮기지 않습니다.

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

관련 자료(영어): [개발 안내서](../../docs/development/README.md), [crate 지도](../../docs/development/crate-map.md), [아키텍처](../../docs/user-guide/en/architecture.md).

---

Nix를 사용한다면 `nix build .#taim`, `nix run .`, `nix develop` 를 쓸 수 있습니다.

---

## CLI

헤드리스 `taim` CLI는 앱을 실행하지 않고도 사용할 수 있으며 자동화, CI, 진단에 유용합니다.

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

### 명령줄 도구

**설정 → 일반 → CLI Companion**에서 `taim`을 설치합니다. 앱 설정을 공유하므로 창 없이 확인, 스크립트, 백업을 수행하거나 셸에서 새 탭을 열 수 있습니다. 변경 명령은 `--dry-run`으로 계획을 보여 주고 `--yes`로만 적용하며 롤백 백업을 남깁니다.

```bash
taim terminal --cwd ~/project
taim doctor --strict
taim connections search prod
taim forwards list --format json
taim oxide export ./profile.taim --connection prod --password-stdin
```

Bash, Zsh, Fish, PowerShell, Elvish 완성을 지원합니다. 전체 명령은 [CLI 안내서(영어)](../../docs/user-guide/en/cli.md)를 참조하세요.

---

<a id="install"></a>

---

## 기술 스택

| 계층 | 기술 | 설명 |
|---|---|---|
| UI | GPUI (Zed) | GPU 기반 즉시 모드, 순수 Rust |
| 런타임 | Tokio + DashMap | 비동기 실행과 동시성 맵 |
| SSH | russh (`ring`) | SSH 스택에 OpenSSL/libssh2 없음, SSH Agent 지원 |
| 터미널 | portable-pty + alacritty_terminal | 로컬 PTY, 터미널 에뮬레이션, Sixel/Kitty 그래픽 |
| 플러그인 | Wasmtime/WASI 및 프로세스 | manifest-only, 제어된 WASM 호스트 호출, 명시적 신뢰가 필요한 로컬 프로세스 |
| AI 및 검색 | SSE + BM25 + HNSW | 제공자 스트리밍, CJK 바이그램, RRF 결합 |
| 편집기 | tree-sitter(구문), 사용자 버퍼 | 다국어, SFTP 기반 |
| 암호화 | ChaCha20-Poly1305 + Argon2id | AEAD + 메모리 하드 KDF(256 MB) |
| i18n | oxideterm-i18n | 내장 로더, 11개 제공 언어 |

---

## 보안

| Concern | Implementation |
|---|---|
| 저장된 자격 증명 | macOS Keychain / Windows Credential Manager / libsecret |
| 메모리의 비밀 정보 | 비밀 정보를 소유한 타입과 임시 버퍼는 지원되는 소유권 경계에서 `zeroize` / `Zeroizing` 사용 |
| 진단 | 지원 출력은 비밀 정보를 담은 원문보다 구조화된 메타데이터와 마스킹된 힌트를 우선 |
| AI 컨텍스트 | 제공자에게 보낼 메시지는 자격 증명 패턴을 마스킹하며, 워크스페이스 컨텍스트와 작업은 사용자가 제어 |
| `.taim` | ChaCha20-Poly1305 + Argon2id |
| CLI writes | dry-run 계획, `--yes` 보호, 롤백 백업 |
| 호스트 키 | `~/.ssh/known_hosts`를 사용하는 TOFU, 예기치 않은 변경 거부 |
| Plugins | Wasmtime/WASI 및 프로세스 | 제어된 WASM 호스트 호출과 OS 샌드박스가 없는 신뢰 기반 로컬 프로세스 |

## 개인정보 보호 및 보안

- 비밀번호와 키는 시스템 키 저장소(macOS Keychain, Windows 자격 증명 관리자, Linux libsecret)에 저장합니다. AI 키는 앱 로그에서 제외합니다.
- 메모리의 비밀 정보는 해제 시 zeroize로 지웁니다.
- 호스트 키는 최초 신뢰 후 `~/.ssh/known_hosts`와 비교하며, 변경되면 거부합니다.
- AI 제공업체에 보내는 텍스트는 먼저 인증 정보를 가립니다.
- 세션 녹화는 기본으로 꺼져 있습니다. 기기에 암호화 저장하고 동기화에서 제외하며 키 입력을 수집하지 않습니다.
- 알림 및 감사도 기본으로 꺼져 있습니다. 켜면 데이터는 기기에 남고 민감한 세부 사항은 암호화되며 Taim 내부 작업만 다룹니다.
- `.taim`는 ChaCha20-Poly1305 및 Argon2id 파생 키(메모리 256 MB, 4회)로 암호화합니다.

---

<a id="build-from-source"></a>

---

## 적법한 사용 안내

Taim은 추가 라이선스 제한 없이 GPL-3.0-only로 배포됩니다. 사용할 때에는 본인이 소유하거나 명시적인 접근 권한을 받은 시스템, 네트워크 및 장치에만 접근하고 관련 법률을 준수하십시오. 무단 접근, 서비스 방해 또는 접근 통제 우회에 Taim을 사용하지 마십시오.

---

## 기여

코드, 문서, 번역, 플러그인, 테스트, 버그 재현 기여를 환영합니다. 큰 변경이나 범위가 명확한 수정은 Issue에서 먼저 논의해 주세요.

```sh
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
```


---

## 지원 및 유지관리

재현 단계와 마스킹된 진단이 포함된 버그 보고 및 회귀를 우선합니다. 기능 요청은 범위, 안전성, Taim의 원격 서버 작업 공간 방향성과의 일치 여부를 기준으로 검토합니다.

<p align="center">
  <a href="https://github.com/AnalyseDeCircuit/oxideterm/stargazers">
    <img src="https://img.shields.io/github/stars/AnalyseDeCircuit/oxideterm?style=social" alt="GitHub stars">
  </a>
</p>

Taim이 작업 흐름에 도움이 된다면 GitHub 스타, 문제 재현 보고, 번역 수정, 플러그인이 프로젝트 지속에 도움이 됩니다.


---

## 링크

- [LINUX DO](https://linux.do/)


---

## 라이선스

**GPL-3.0-only**. 자세한 제3자 고지는 [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md)에, 추가 고지는 [`NOTICE`](../../NOTICE)에 기록되어 있습니다.

---

## 감사의 말

`russh`, `GPUI`, `alacritty_terminal`, `portable-pty`, `wasmtime`, `tree-sitter` 프로젝트에 감사드립니다.
