<h1 align="center">⚡ Taim</h1>

<p align="center">
  <strong>KI-gestützter nativer Betriebsarbeitsbereich für Remote-Server — native App aus reinem Rust</strong>
  <br>
  SSH, Mosh, Telnet, serielle Terminals, RDP/VNC, SFTP, Portweiterleitung und leichtes Editieren in einem nativen Arbeitsbereich.
  <br>
  GPU-gerendert. Kostenlos. Kein Konto nötig.
  <br>
  <strong>Kein Electron. Kein gebündeltes WebView. Keine Telemetrie. Kein Abo. BYOK zuerst. Reines Rust-SSH ohne OpenSSL/libssh2.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-2.0.30-blue" alt="Version">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="Plattform">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="Lizenz">
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange" alt="Rust 2024">
  <img src="https://img.shields.io/badge/ui-GPUI-green" alt="GPUI">
</p>

<p align="center">
  <sub>Open Source, lokal orientiert und GPU-gerendert mit GPUI.</sub>
</p>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.zh-Hans.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.es.md">Español</a> | <a href="README.it.md">Italiano</a> | <a href="README.pt-BR.md">Português</a> | <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <img src="../../docs/media/taim-native-hero.png" alt="Taim Funktionsübersicht" width="920">
</p>

[![Downloads](https://img.shields.io/github/downloads/AnalyseDeCircuit/oxideterm/total)](https://github.com/AnalyseDeCircuit/oxideterm/releases)

[**Herunterladen**](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest) ·
[**Dokumentation**](https://oxideterm.app) ·
[**Änderungsprotokoll**](../../.github/release-notes/stable-changelog.md) ·
[**Problem melden**](https://github.com/AnalyseDeCircuit/oxideterm/issues) ·
[**WeChat-Gruppe**](https://github.com/AnalyseDeCircuit/oxideterm/issues/752) ·
[**LINUX DO-Community**](https://linux.do/)

> **Note — Taim is a fork.** This project is distributed by **Lytton** (China) as an independent product named **Taim**. It is derived from the upstream open-source project **OxideTerm** (original author **AnalyseDeCircuit**), licensed under **GPL-3.0-only**. The GPL-3.0 license text continues to govern every copy of this distribution. See [`LEGAL.md`](../../LEGAL.md) for the user-facing legal notice and see [`FORK.md`](../../FORK.md) for the project-level fork manifest covering upstream attribution, downstream redistribution obligations, trademarks, and issue triage. The upstream repository is at <https://github.com/AnalyseDeCircuit/OxideTerm>; Taim source is published at <https://gitee.com/lyttonlee/taim-app>.

---

## Was Taim ist

Taim ist ein Open-Source-Arbeitsbereich für SSH und Remote-Betrieb. Terminal, Dateien, Portweiterleitungen, Host-Werkzeuge und Remote-Desktops bleiben in einem gemeinsamen Arbeitsbereich.

**Was Sie tun können:**

- SSH, Mosh, Telnet, serielle Verbindungen, RDP/VNC, SFTP, Portweiterleitungen, lokale Shells und leichtes Editieren in einem Arbeitsbereich verwalten
- Remote-Arbeit mit Grace-Period-Wiederverbindung über kurze Netzwerkausfälle hinweg aufrechterhalten
- Taim Copilot aktive Sitzungen prüfen und freigegebene Arbeitsbereichsaktionen über Ihren eigenen KI-Anbieter ausführen lassen

Verbindungen und Betriebsdaten bleiben unter Ihrer Kontrolle. Für Taim Copilot verwenden Sie Ihren eigenen KI-Anbieter; ein Konto ist nicht erforderlich.

---

<details>
<summary><b>Speichervergleich mit Taim 1.x</b></summary>

Leerlaufspeicher vor und nach dem Wechsel von Tauri (1.x) zu nativem GPUI (2.0). Die 1.x-Werte enthalten die WebView-Prozesse.

| Plattform | 1.x (Tauri) | 2.0 (nativ) | Rückgang |
|---|---:|---:|---:|
| macOS | 318.7 MB | 81.3 MB | 74% |
| Windows | 182.4 MB | 23.5 MB | 87% |

![Leerlaufspeicher von Taim 1.x und 2.0 in der Prozessüberwachung](../../docs/screenshots/oxideterm-memory-comparison.png)

</details>

---

## Warum Taim?

| Wenn Ihnen wichtig ist … | Taim bietet Ihnen … |
|---|---|
| Ein Remote-Knoten, viele Werkzeuge | Terminal, SFTP, Portweiterleitung, RDP/VNC, trzsz, native IDE, Monitoring und Taim Copilot AI bleiben an denselben Arbeitsbereich gebunden |
| Eine Desktop-App ohne Electron oder gebündelte WebView | GPUI zeichnet die Oberfläche direkt auf einer GPU-Fläche, ohne Browser-Laufzeit auszuliefern |
| Local-first-Betriebsabläufe | SSH, Telnet, SFTP, Weiterleitung, RDP/VNC, lokale Shell, serielle Terminals und Konfiguration funktionieren ohne Anmeldung |
| BYOK-Taim Copilot-AI statt Plattformguthaben | Taim Copilot verwendet Ihren OpenAI-, Anthropic-, Gemini-, Ollama- oder OpenAI-kompatiblen Endpunkt mit MCP, RAG, anbieterabhängigen Denkstufen und genehmigten Arbeitsbereichsaktionen |
| Stabiles Wiederverbinden | Grace Period prüft die alte Verbindung 30 Sekunden lang, bevor sie ersetzt wird, damit TUI-Anwendungen kurze Netzunterbrechungen überstehen |
| Reines Rust-SSH und Schutz von Zugangsdaten | Der SSH-Stack nutzt `russh` + `ring` ohne OpenSSL/libssh2; gespeicherte Zugangsdaten liegen im Betriebssystem-Schlüsselbund und `.taim`-Pakete verwenden ChaCha20-Poly1305 + Argon2id |


---

## Screenshots

Die folgenden Screenshots zeigen Terminal-, Datei-, Editor- und Weiterleitungsabläufe in Taim.

Die Screenshots zeigen Beispielverbindungen, Beispielwerte für lauschende Ports, Beispieldateien und Beispielinhalte im Editor.

### Startseite

Stellen Sie eine gespeicherte Verbindung wieder her, öffnen Sie ein lokales Terminal oder importieren Sie Verbindungen direkt von der Startseite.

![Taim-Startseite mit gespeicherten Verbindungen und Schnellaktionen](../../docs/screenshots/welcome.png)

### Gemischter Arbeitsbereich

Ein SSH-Terminal, ein lokales Terminal, Markdown-Notizen und SFTP gemeinsam in einem Tab. Kombinieren Sie Seiten verschiedener Server und Ihres eigenen Rechners in bis zu 16 Bereichen.

![Arbeitsbereich mit vier Bereichen für SSH, ein lokales Terminal, Notizen und SFTP](../../docs/screenshots/mixed-workspace.png)

### Sitzungsverwaltung

Gespeicherte Verbindungen in Gruppen organisieren und aus der SSH-Konfiguration oder anderen Clients importieren.

![Sitzungsverwaltung mit gruppierten Beispielverbindungen](../../docs/screenshots/session-manager.png)

### Terminal

Eine SSH-Sitzung. Die Seitenleiste zeigt die Werkzeuge dieses Servers: weitere Terminals, SFTP, IDE und Portweiterleitung.

![SSH-Terminal mit farbiger Ausgabe und Verbindungsaktionen in der Seitenleiste](../../docs/screenshots/terminal/SSHTERMINAL.png)

### Dateien

Lokale und entfernte Ordner nebeneinander, darunter die Übertragungswarteschlange.

![SFTP-Dateimanager mit zwei Bereichen und Übertragungswarteschlange](../../docs/screenshots/sftp/sftp.png)

### IDE

Remote-Projekt öffnen und Dateien in Tabs bearbeiten.

![Remote-Projekt in der integrierten IDE](../../docs/screenshots/miniIDE/miniide.png)

### Portweiterleitung

Taim zeigt die lauschenden Ports des Servers. Leiten Sie sie mit einem Klick weiter oder nutzen Sie eine Schnellweiterleitung für Werkzeuge wie Jupyter.

![Portweiterleitung mit Schnellvorlagen und einer Liste lauschender Ports auf dem Server](../../docs/screenshots/PORTFORWARD/PORTFORWARD.png)

### Remotedesktop

Öffnen Sie einen RDP-Desktop in einem Tab. Darunter können Sie die Anzeigegröße anpassen oder die Verbindung wiederherstellen.

![RDP-Desktop im Taim-Arbeitsbereich](../../docs/screenshots/rdp-desktop.png)

### Plugin-Verwaltung

Verwalten Sie installierte Plugins und stöbern Sie im Plugin-Marktplatz.

![Plugin-Verwaltung mit installierten Plugins und Kategoriefiltern](../../docs/screenshots/plugin-manager.png)

### Cloud-Synchronisierung

Sehen Sie den Status und Verlauf der verschlüsselten Synchronisierung auf Ihrem eigenen Server.

![Übersicht der Cloud-Synchronisierung mit Beispielversionen und letzten Aktivitäten](../../docs/screenshots/cloud-sync.png)

<details>
<summary><b>So bearbeiten Sie eine Datei in einem Docker-Container</b></summary>

![Eine Datei in einem Docker-Container mit Taim bearbeiten und speichern](../../docs/media/container-file-edit.gif)

</details>


---

## Für Remote-Betrieb entwickelt

Taim hält Verbindungen, Dateien, Weiterleitungen, Host-Werkzeuge, Automatisierung und KI-Kontext in einem Rust-Arbeitsbereich. Werkzeuge teilen dieselbe Serveridentität und denselben Sitzungslebenszyklus.

| Aspekt | Ansatz mit gebündeltem Browser | Taim |
|---|---|---|
| **Rendering** | Browser-Engine und Web-Layout | GPUI auf einer GPU-Fläche |
| **Terminal-Datenfluss** | WebSocket → JS-Ereignisschleife → xterm.js | Rust-Eingabe → `TerminalState`-Änderung → GPUI-Rendern |
| **Verbindungslebenszyklus** | Auf Frontend- und Backend-Schichten verteilt | Eine In-Process-Pipeline für Verbindung und Wiederverbindung |
| **KI-Kontext** | Über eine Anwendungsbrücke kopiert | Mit Nutzerfreigabe aus dem aktiven Arbeitsbereich aufgebaut |
| **Plugin-Laufzeit** | Browser-Skripting-Umgebung | Manifest-only-, begrenzte WASM- und vertrauensabhängige Prozesspfade |
| **CLI** | Erfordert eine laufende Desktop-App | Eigenständiges Programm mit direkter Crate-Verknüpfung |
| **Runtime-Grenze** | Desktop-Wrapper plus Browser-Laufzeit | Nativer Prozess ohne gebündelte Browser-Laufzeit |


---

## Funktionen

| Kategorie | Funktionen |
|---|---|
| **Sitzungsverwaltung und Importe** | Gespeicherte Verbindungen mit Tags, Farben, Symbolen und Notizen durchsuchen, sortieren, gruppieren und verschachteln; Import aus `~/.ssh/config` (einschließlich `Match`, `ProxyJump` und `RemoteCommand`) oder aus SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell und XTerminal mit Vorschau vor dem Speichern; importierte Hosts bleiben mit der Konfigurationsdatei synchron, und gespeicherte Verbindungen lassen sich erneut exportieren |
| **Portable Version und Installationskanäle** | Windows-Installer für x64/ARM64 sowie portable `.zip`-Archive, DMG und `.app`-Archive für macOS, AppImage, `.deb` und `.rpm` für Linux; die Release-Assets tragen Signaturen und eine `sha256sums.txt` zur Prüfung, Nix-Builds stehen als `nix build .#taim` bereit |
| **Befehlsleiste und Vervollständigung** | Untere Befehlsleiste mit mehrzeiliger Eingabe, Verlauf, integrierter und benutzerdefinierter Vervollständigung, anheftbaren Quick-Command-Gruppen und Befehlsfalten, die den Exit-Code erhalten |
| **Terminal und Verbindungen** | Lokale Shells, SSH, Mosh, Telnet, seriell, geteilte Bereiche, freier Eingabemodus, konfigurierbare Sitzungsprotokolle, nativer tmux -CC-Steuerungsmodus mit Pane-Layout und ziehbaren Trennlinien, benannte Broadcast-Gruppen, erweiterte Befehlsübertragung an mehrere Ziele, Multi-Hop-Routen und stabile Wiederverbindung |
| **Dateien und Remote-Bearbeitung** | SFTP, Übertragungswarteschlangen, Lesezeichen, sichere Schreibvorgänge, Projektbäume und Mehrfachbearbeitung |
| **Weiterleitung und Netzwerk** | Lokale, entfernte und dynamische SOCKS5-Weiterleitung, gespeicherte Regeln und Socket-Debugging |
| **Host-Betrieb und Remote-Desktop** | Überwachung, Prozesse, Dienste, Logs, Ports, Aufgaben, Datenträger, Pakete, Container, tmux, RDP und VNC |
| **Taim Copilot und Automatisierung** | Eigene KI-Anbieter, MCP, lokales RAG, Agent Skills, freigegebene Aktionen, verschlüsselte Cloud-Synchronisierung und CLI |
| **Erweiterungen und Personalisierung** | Manifest-only-, WASM- und Prozess-Plugins, eigene Tabs, Schnellbefehle, Themes, Hintergrundbilder, Tastenkürzel und 11 Sprachen |

---

## Funktionsdetails

Mit *(Plugin)* markierte Funktionen werden über den Plugin-Marktplatz der App installiert.

### Arbeitsbereich

- Sitzungsmanager mit Suche, Sortierung, Gruppen, Import/Export, verschachtelten Gruppen, Tags, Farben, Symbolen und Notizen
- Import aus `~/.ssh/config` mit `Match`-Blöcken, `ProxyJump`-Ketten und `RemoteCommand`; importierte Hosts bleiben aktuell
- Import aus SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell und XTerminal (SSH) mit Vorschau vor dem Speichern
- Tab-Bereiche für alle Tabs, globale Seiten, lokale Terminals oder einen Server; ausgeblendete Sitzungen laufen weiter
- Bis zu 16 Bereiche pro Tab mit Terminals, SFTP, IDE, Weiterleitungen, Notizen, Einstellungen und Remote-Desktops
- Abgetrennte Fenster: Tabs ohne Sitzungsabbruch auslagern und zurückholen
- 2–16 offene Terminals ohne erneute Verbindung als Raster anordnen
- Befehlspalette für Aktionen und gespeicherte Verbindungen sowie Zen-Modus für eine einzelne Seite
- Lokale Terminalprofile mit eigener Shell, Startverzeichnis und Symbol
- Wiederherstellung von Arbeitsbereich, Fenstergröße, Vollbild und Bildschirmposition beim Start

### Terminal

- Automatische Erkennung lokaler Shells: Unix-Shells, Eingabeaufforderung, Windows PowerShell, PowerShell Core, Git Bash und Nushell
- Geteilte Bereiche mit verschiebbaren Trennlinien; neue lokale Bereiche übernehmen das Arbeitsverzeichnis
- Suche mit regulären Ausdrücken, Groß-/Kleinschreibung und mehrzeiligen Abfragen, getrennt je Bereich
- Shell-Integration für Bash, Zsh, Fish, Nushell und PowerShell: Arbeitsverzeichnisse, Exitcodes, Befehlsmarkierungen und Remote-Installation aus der App
- Abgeschlossene Befehlsausgaben einklappen und Exitstatus behalten
- Befehlsleiste mit mehrzeiliger Eingabe, Verlauf, integrierter und benutzerdefinierter Befehlsvervollständigung sowie Schnellbefehlen
- Unscharfe Verlaufsvorschläge und optionaler, neustartfester Verlauf pro Verbindung
- Freier Eingabemodus zum Bearbeiten des aktuellen Befehls mit der Maus
- Mehrzeiliges Einfügen vor dem Senden bearbeiten, mit Rückgängig und Entfernen von Codeblock-Begrenzungen
- Auslöser für Text oder reguläre Ausdrücke: Eingaben senden, Schnellbefehle ausführen, Programme starten oder Treffer anklickbar machen
- Semantische Färbung unformatierter Ausgaben wie Fehler, Git-Zustände, Rechte, Adressen und Daten; Schlüsselwort- und Regex-Hervorhebung
- Anklickbare URLs und Dateipfade, Zeitstempel je Zeile mit Millisekunden und Markierungen ungelesener Tab-Ausgaben
- Sixel- und Kitty-Grafik einschließlich Kitty-Animationen
- Nativer `tmux -CC`-Steuerungsmodus mit Bereichsanordnung und verschiebbaren Trennlinien
- Synchronisierte Eingabegruppen und Befehlsversand als Text oder Hex mit Tempo, Intervallen und Wiederholungen
- Schnellbefehle mit Gruppen, Anheften, Text-, Auswahl- oder geheimen Parametern und Host-Anzeigeregeln
- Sitzungsprotokolle mit Namensvorlagen, Größen-/Aufbewahrungsgrenzen und optionalem ANSI; `.cast`-Aufzeichnungen mit integriertem Player
- Kopieren, Ausschneiden und Einfügen für Vim-, Neovim- und Emacs-Auswahlen, lokal und in unterstützten SSH-Sitzungen
- Backspace-/Delete-Sequenzen und Textkodierung pro Verbindung

### Verbindungen

- SSH-Anmeldung per Passwort, privatem Schlüssel, OpenSSH-Zertifikat, verwaltetem Schlüssel, SSH-Agent, interaktiver Tastaturabfrage oder Kerberos
- SSH-Agent-Erkennung oder eigener Endpunkt (`SSH_AUTH_SOCK` unter macOS/Linux, `\\.\pipe\openssh-ssh-agent` unter Windows) und Agent-Weiterleitung
- Ed25519-, RSA- und ECDSA-Schlüssel, ChaCha20-Poly1305 und AES-GCM, einstellbare Algorithmusreihenfolge und Kompatibilität für ältere Server
- TOTP-Codes bei passenden Abfragen automatisch erzeugen und einfügen, auf Server und Sprunghosts
- FIDO-Sicherheitsschlüssel (`ed25519-sk`, `ecdsa-sk`) mit PIN- und Berührungsabfrage *(Plugin)*
- Sprunghost-Ketten mit separater Anmeldung je Hop, HTTP-CONNECT-/SOCKS5-Proxys und ProxyCommand
- Grace-Period-Wiederverbindung mit Wiederherstellung von Weiterleitungen, Fortsetzung von Übertragungen und erneutem Öffnen der Editordateien
- Eine gemeinsame Verbindung pro Server oder getrennte Anmeldung für jedes neue Terminal
- Vertrauenswürdige oder nicht vertrauenswürdige X11-Weiterleitung
- Temporäre Verbindungen ohne Speichern sowie `ssh://`-, `telnet://`-, `mosh://`-, `rdp://`- und `vnc://`-Links zur App
- Mosh mit adaptiver lokaler Echo-Vorhersage *(Plugin)*
- Telnet mit Optionsaushandlung, Proxy-Routing und konfigurierbaren Zeilenenden
- Serielle Ports mit Baudrate, Datenbits, Parität, Stoppbits, Flusskontrolle, Hex-Ein-/Ausgabe sowie Break, DTR und RTS
- Bluetooth-LE-Terminals über Nordic UART Service oder eigene GATT-Charakteristiken

### Dateien und Übertragungen

- Lokaler/entfernter Dateimanager mit zwei Bereichen, Favoriten, Pfadvervollständigung und Listen-/Baumansicht
- Zusammengehörige lokale und entfernte Lesezeichen je Verbindung
- Parallele Übertragungen mit Tempolimit, Restzeit, Pause, Fortsetzung und Wiederholung; unterbrochene SFTP-Transfers erscheinen nach Neustart pausiert
- Konflikte durch Überschreiben, Überspringen oder Umbenennen behandeln, einzeln oder für alle Dateien
- SFTP mit automatischem SCP-Rückgriff bei fehlendem SFTP-Subsystem
- Eigenständige SFTP-Verbindungen und Server-zu-Server-Übertragungen über die App
- FTP und explizites FTPS
- Dateien auf ein SSH-Terminal ziehen, um sie ins aktuelle Verzeichnis hochzuladen
- `trz`/`tsz` (trzsz) und `rz`/`sz` (ZMODEM) in der Remote-Shell; XMODEM, YMODEM und ZMODEM seriell
- Vorschau für Text, Code, Markdown, Bilder, Audio, Video, Hex und Schriftarten
- PDF-, SQLite-, Zertifikat- und Binärbetrachter *(Plugin)*
- Vom Terminal ins gleiche SFTP-Verzeichnis wechseln und SFTP-Verzeichnisse ans Terminal übergeben

### Editor und IDE

- Remote-IDE über SFTP, einfache Shell-Befehle oder Remote-Agent mit Symbolindex, Vervollständigung und Dateiüberwachung
- Inaktives Terminal mit gleichem Benutzer, Container und Verzeichnis in eine IDE umwandeln
- Tabs, Projektbaum mit Mehrfachauswahl, Projektsuche und Ersetzen mit Regex und Erfassungsgruppen
- Dateien bis 100 MiB, unter Erhalt von Kodierung, BOM und Zeilenenden
- Sicheres Speichern mit Konfliktbehandlung und optionalem automatischem Speichern beim Tab-Wechsel
- Offene Dateien und ungespeicherte Änderungen nach Neustart wiederherstellen
- Git-Ansichten für Branches, Worktrees, Staging, Verlauf, voraus-/zurückliegende Commits sowie Merge-/Rebase-Zustände
- Projektaufgaben erkennen und ausführen
- Syntaxhervorhebung für 15 eingebaute und über 20 weitere Plugin-Sprachen *(Plugin)*
- Markdown-Vorschau mit Tabellen, Formeln und Fußnoten

### Portweiterleitung und Netzwerk

- Lokale, entfernte und dynamische SOCKS5-Weiterleitungen mit gespeicherten, beim Verbinden startbaren Regeln
- Lauschende Serverports erkennen und mit einem Klick weiterleiten
- Eigenständige SSH-Tunnel ohne Terminal, optional beim App-Start
- Weiterleitungen nach Wiederverbindung herstellen; manuell gestoppte Regeln bleiben gestoppt
- App-weiter Proxy und vertrauenswürdige Systemzertifikate einschließlich Unternehmens-CAs für Netzwerkanfragen
- Verbindungstopologie und gezieltes Socket-Debugging

### Remote-Desktop

- RDP und VNC mit Tastatur, Maus, Zwischenablage, Skalierung und Wiederverbindung *(Plugin)*
- RDP mit mehreren Monitoren und Netzwerkqualitätsprofilen *(Plugin)*
- VNC über VeNCrypt TLS *(Plugin)*
- RDP und VNC über SSH-Sprunghosts *(Plugin)*
- WSLg-Anwendungen im integrierten Betrachter (Windows)

### Host-Werkzeuge

- Für den lokalen Rechner und beliebige SSH-Server
- CPU, Speicher, Swap, Datenträger, Netzwerk, Last und Latenz mit Verlaufskurven
- Prozesse (Signale, Anhalten/Fortsetzen, nice), Dienste (systemd, launchd, BSD, Windows), geplante Aufgaben und Pakete; winget-Upgrades und Deinstallationen unter Windows
- Protokolle mit Vorlagen und Live-Verfolgung, lauschende Ports mit Expositionshinweisen und Dateisysteme mit Speicherplatzwarnungen
- Docker-Container: Status, Ports, Start, Stopp, Neustart und Protokolle
- GPU-/NPU-Überwachung für NVIDIA, AMD ROCm, Hygon DCU, Huawei Ascend, Intel XPU, Moore Threads MUSA und Cambricon
- tmux-, Zellij- und Herdr-Sitzungen: anhängen, erstellen, teilen und umbenennen
- Verbindungspool- und Verbindungsmatrix-Dashboards sowie SSH-Latenz in der Terminalleiste

### Taim Copilot-KI

- OpenAI (einschließlich Responses API), Anthropic, Gemini, DeepSeek, xAI Grok, Xiaomi MiMo, Ollama oder OpenAI-kompatible Endpunkte mit einstellbarem Denkaufwand
- Kontext aus ausgewählten Terminals, Dateien und Einstellungen; Werkzeuge für Befehle, interaktive Programme, Dateibearbeitung und Datentransfer
- Nur-Lesen-, Standard- oder freigabefreier Modus, Berechtigungen je Werkzeugkategorie, Befehlsregeln und zusätzliche Prüfung destruktiver oder zugangsdatenbezogener Befehle
- Bildanhänge, Gesprächsverzweigungen, bearbeitbare Nachrichten und wartende Folgefragen
- Parallele Unteragenten, Hintergrundaufgaben und Fortsetzung unterbrochener Aufgaben
- Codex und Claude Code über ACP sowie Starter für OpenCode, Antigravity, Cursor, Grok Build, GitHub Copilot CLI, Qwen Code und Kimi CLI *(Plugin)*
- MCP-Server über stdio, Streamable HTTP oder älteres SSE
- Externe MCP-Steuerung: Editoren und andere KI-Werkzeuge nutzen gespeicherte Verbindungen über Taim mit widerrufbaren Rechten je Werkzeuggruppe
- [Agent Skills](../../docs/agent-skills.md) (`SKILL.md`) mit `/skill-name`-Vervollständigung
- Markdown-Wissensbasis mit BM25- und HNSW-Vektorsuche, CJK-Tokenisierung und Mermaid-Vorschau

### Sicherheit

- App-Sperre mit Touch ID (macOS) oder Windows Hello (Windows), während Verbindungen weiterlaufen
- Gespeicherte sudo-/su-Passwörter bei Abfragen anbieten, begrenzt auf lokalen Rechner, Verbindung oder Host-Muster; optionales TOTP für zweistufige Abfragen
- Aktionsaudit mit Filtern, Aufbewahrungsgrenzen und JSON-/CSV-Export
- Verschlüsselte Sitzungsaufzeichnung mit Wiedergabe, Positionssuche und Geschwindigkeitssteuerung
- Berechtigungen vor Plugin-Aktivierung prüfen

### Synchronisierung und Sicherung

- Cloud-Synchronisierung über WebDAV, S3-kompatible Speicher einschließlich Alibaba Cloud OSS, Git-Repository, GitHub Gist, Dropbox, OneDrive, Google Drive oder HTTP JSON
- Synchronisierte Daten wählen, Änderungen mehrerer Geräte zusammenführen und Konflikte einzeln lösen
- Wiederherstellbare Sicherungen und Wiederaufnahme unterbrochener Synchronisierungen
- Verschlüsselte `.taim`-Pakete für Verbindungen, Weiterleitungen, Einstellungen, Schnellbefehle und Schlüssel; beim Import überspringen, umbenennen, ersetzen oder zusammenführen
- Portabler Betrieb aus einem Ordner mit eigenem verschlüsseltem Schlüsselspeicher
- App-interne Updates über Stable- oder Beta-Kanal

### Personalisierung

- Helles, dunkles oder Systemdesign mit getrennten App-/Terminal-Themes und Theme-Editor
- Hintergrundbilder, Animationen und Videos sowie erzeugter Nebel, Partikel, Meteore und Wasserkaustiken; zusätzliche Medienpakete *(Plugin)*
- Fenstertransparenz und Eckenstile
- Schriftstapel mit eigenen CJK-Schriften, Ligaturen und Gewichten sowie unabhängiger Editortypografie
- Oberflächenskalierung, Cursorstil, Innenabstände und Bewegungseinstellungen
- Eigene Tastenkürzel und durchsuchbare, neu anordenbare Einstellungen
- 11 Oberflächensprachen, IME-Eingabe und bidirektionaler Text

### Plugins

| Typ | Ausführung | Zugriff |
|---|---|---|
| **Manifest** | Deklarative Erweiterung | Keiner; kein Code wird ausgeführt |
| **WASM** | Wasmtime/WASI oder Hilfsprozess | Nur gewährte Host-Fähigkeiten |
| **Prozess** | Gewöhnlicher lokaler Prozess | Zugriff wie ein lokales Programm; keine Betriebssystem-Sandbox |

Prozess-Plugins nur aus vertrauenswürdigen Quellen installieren. Plugins für Taim 1.x können noch erscheinen, werden von 2.x jedoch nicht ausgeführt.

---

<div align="center">

<a href="../../docs/media/ai-terminal-demo.mp4">
  <img src="../../docs/media/ai-terminal-demo.gif" alt="Taim Copilot öffnet ein Terminal in Taim" width="920">
</a>

*Taim Copilot folgt einer Nutzeranfrage und öffnet ein Terminal in Taim.*

</div>

---

## Installation

[Neueste Version herunterladen](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest)

| Betriebssystem | x64 | ARM64 |
|---|---|---|
| **macOS** | DMG (Intel) | DMG (Apple Silicon) |
| **Windows** | Installationsprogramm (`.exe`) · Portabel (`.zip`) | Installationsprogramm (`.exe`) · Portabel (`.zip`) |
| **Linux** | AppImage · `.deb` · `.rpm` | AppImage · `.deb` · `.rpm` |

Die Release-Seite enthält außerdem portable Archive, Signaturen und `sha256sums.txt` zur Downloadprüfung.

### macOS

Falls Sie die DMG-Datei manuell installieren und Gatekeeper die App blockiert, entfernen Sie das Quarantäneattribut:

```bash
xattr -cr /Applications/Taim.app
```

### Windows

Wenn Sie den `.exe`-Installer manuell ausführen und SmartScreen eine Warnung anzeigt, wählen Sie **Weitere Informationen → Trotzdem ausführen**.

### Linux

```bash
# AppImage
chmod +x Taim_*_linux_*.AppImage && ./Taim_*_linux_*.AppImage

# Debian / Ubuntu
sudo dpkg -i Taim_*_linux_*.deb && sudo apt-get install -f

# Fedora / RHEL-compatible
sudo dnf install ./Taim_*_linux_*.rpm

```

### Wenn das Fenster nicht gezeichnet wird

Setzen Sie `TAIM_RENDER_PROFILE=compatibility` in der Umgebung und starten Sie Taim neu.

### Erste Schritte

1. Öffnen Sie den **Sitzungsmanager** und fügen Sie einen Server hinzu oder importieren Sie Hosts aus `~/.ssh/config`.
2. Verbinden Sie sich, um ein Terminal zu öffnen.
3. Öffnen Sie vom selben Server aus SFTP, Weiterleitungen oder die IDE.
4. Für Taim Copilot fügen Sie in den **Einstellungen** einen KI-Anbieter hinzu.

---

Zum Bauen aus dem Quellcode siehe den Abschnitt „Aus dem Quellcode ausführen“ weiter unten.

---

## Architektur

Taim vereint Terminal, SSH, Telnet, RDP, VNC, SFTP, Forwarding, IDE, KI, Plugins und CLI in einer Rust-Architektur. Die technischen Details folgen unten.

<details>
<summary><strong>Architektur, SSH-Internals, GPUI-Shell, Reconnect, KI, Plugins und mehr</strong></summary>
<br>

### Architektur — Kern in einem Prozess, keine WebView-Bridge

```text
GPUI Render Loop
  WorkspaceApp / Tab surfaces / GPUI views
        │ in-process Arc<> / async
Domain Crates
  NodeRouter → SshConnectionRegistry
  TerminalState ← SSH PTY channel
  SftpSession / ForwardingRuntime / IdeWorkspace
  Ai/ACP Entities / CloudSync / Plugin Runtimes
```

Zwischen UI und SSH/Terminal-Backend gibt es keine Serialisierungsgrenze. Terminal-Bytes mutieren `TerminalState` direkt; GPUI liest den State und erzeugt GPU draw calls.

### Reines Rust-SSH — russh (ring)

- **Kein OpenSSL/libssh2 im SSH-Stack** — die SSH-Kryptografie wird von `ring` bereitgestellt
- Vollständiges SSH2: Key Exchange, Channels, SFTP-Subsystem, Portweiterleitung
- ChaCha20-Poly1305 / AES-GCM, Ed25519/RSA/ECDSA-Schlüssel
- SSH Agent unter Unix (`SSH_AUTH_SOCK`) und Windows (`\\.\pipe\openssh-ssh-agent`)
- Mehrstufiges ProxyJump mit unabhängiger Authentifizierung pro Hop

### Smart Reconnect mit Grace Period

1. SSH-keepalive timeout erkennen, ohne JavaScript timer throttling
2. Terminal-Panes, SFTP-Transfers, Forwards und IDE-Dateien snapshotten
3. Die alte Verbindung 30 Sekunden lang während der Grace Period prüfen, damit TUI-Apps Netzwerkwechsel überstehen können
4. Wenn die Wiederherstellung scheitert: neu verbinden, Forwards wiederherstellen, Transfers je nach Strategie fortsetzen oder neu versuchen und IDE-Dateien erneut öffnen

Pipeline: `queued → snapshot → grace-period → ssh-connect → await-terminal → restore-forwards → retry-or-resume-transfers → restore-ide → verify → done`

### SSH-Verbindungspool und Node-Routing

- Im Standardmodus kann eine physische SSH-Verbindung Terminal-Panes, SFTP, Port-Forwards und IDE-Arbeit bedienen; ein Terminal kann bei Bedarf eine eigene Verbindung verwenden
- Jede Verbindung durchläuft `connecting → active → idle → link_down → reconnecting`
- UI-Kommandos adressieren `nodeId`; `NodeRouter` löst die aktive `connectionId` atomar auf
- `NodeRuntimeStore` hält den Node-Laufzeitstatus und exportiert Topologie-Snapshots; Workspace-Helfer schreiben diese Snapshots in `session_tree.json`, während Live-Handles beim Start neu aufgebaut werden
- Jump-Host-Ausfälle propagieren `link_down` auf nachgelagerte Nodes

### Taim Copilot KI

Taim Copilot bleibt BYOK zuerst, mit Kontextaufbau direkt im Prozess:

- Anbieter: OpenAI, Anthropic, Gemini, Ollama oder jeder OpenAI-kompatible Endpunkt
- MCP: stdio- und SSE-Transports, Tool Discovery und Invocation
- RAG: BM25-Volltext, HNSW-Vektorindex, Reciprocal Rank Fusion, CJK-Bigram-Tokenizer
- Nachrichten an Anbieter durchlaufen eine Redigierung für Zugangsdatenmuster; Arbeitsbereichskontext und Aktionen bleiben unter Nutzerkontrolle
- API-Schlüssel liegen im Systemschlüsselbund und werden bewusst aus strukturierten Logs und Nachrichten des Desktop-Kerns ausgeschlossen

### GPUI Desktop-Shell

Die UI wird direkt mit GPUI gezeichnet, ohne DOM/CSS/JavaScript-Rendering-Pipeline:

- Workspace-Tab-Typen: lokale, SSH-, Telnet-, serielle, RDP-, VNC-, SFTP, IDE, Forwards, Settings, Plugins, Topology und mehr
- Binärer Pane-Tree mit ziehbaren Dividern, bis zu vier Panes pro Terminal-Tab
- Command Palette, globale Tastenkürzel und Sidebars bestehen aus GPUI-Primitives
- Immediate-mode Rendering reagiert auf Rust-State ohne Serialisierungs-Roundtrip

### Terminalzustand und Rendering

Terminal-Rendering wird zuerst als Rust-State modelliert und anschließend von GPUI gezeichnet:

- PTY-Ausgabe landet in `TerminalState`; Scrollback, Cursor, Auswahl, Marks und Suchzustand bleiben in Rust
- Die Rendering Policy kann zwischen Boost, Normal und Idle wechseln, ohne auf einen Browser Event Loop zu warten
- Sixel- und Kitty-Grafiken werden als terminal-eigene Assets verfolgt, nicht als DOM-Nodes oder Canvas-Overlays
- Split Panes teilen dasselbe Arbeitsbereichsstatus-Modell, sodass Tab-Restore und Reconnect die Terminal-Topologie gemeinsam snapshotten können

### SFTP- und IDE-Workspace

Remote-Dateien sind Teil desselben Node-Workspace und keine getrennte Nebenfunktion:

- SFTP-Sessions werden über `NodeRouter` mit einer Verbindungsgeneration aufgelöst; Reconnect kann eine gültige Sitzung neu erwerben, aber eine Operation der alten Generation wird nie still durch eine neue Verbindung ersetzt
- Transfer Queues verfolgen Richtung, Fortschritt, Retry-Zustand und Speed Limits unabhängig von den sichtbaren Datei-Panes
- IDE-Tabs halten Dirty Buffers, Remote-Pfade, Conflict State und Restore-Metadaten zusammen
- Remote Writes nutzen staged/atomic behavior, wo das Backend es unterstützt, damit normale Edit-Flows keine Partial Writes sehen

### Plugins, CLI und Diagnosen

Erweiterungen und Support-Flächen folgen klaren Rust-eigenen Grenzen:

- Plugins unterstützen Manifest-only-, WASM- und normale Prozesspfade. WASM nutzt die integrierte Wasmtime/WASI-Laufzeit; Prozess-Plugins sind lokale Prozesse ohne Betriebssystem-Sandbox.
- Die CLI linkt direkt gegen Domain Crates für doctor, settings, connections, forwards, portable bundles, backups und reports
- Diagnosen bevorzugen Zähler, Pfade, Feature-Flags und redigierte Hinweise statt roher payloads mit Geheimnisse
- Mutierende CLI-Flows nutzen dry-run plans, `--yes` guards und rollback backups, wo anwendbar

### Portweiterleitung — Lock-Free I/O

- Local `-L`, Remote `-R`, Dynamic SOCKS5 `-D`
- Ein einzelner `ssh_io`-Task besitzt jeden SSH Channel und vermeidet `Arc<Mutex<Channel>>`
- Reconnect Auto-Restore, Death Reporting und Idle Timeout

### trzsz — In-Band-Dateitransfer

trzsz nutzt weiterhin den Terminal-Stream, ohne zusätzlichen Port oder Remote-Agent:

- Upload/download über den bestehenden Terminal-Stream
- Funktioniert durch ProxyJump-Ketten
- Native Dateiauswahl vermeidet Browser-Speichergrenzen
- Bidirektional, Verzeichnis-Support, konfigurierbare Limits

### `.taim` verschlüsselter Export

- **ChaCha20-Poly1305 AEAD** authenticated encryption
- **Argon2id KDF**: 256 MB memory cost, 4 iterations, erhöht die Kosten für GPU-Bruteforce
- Enthält connections, forwards, settings, quick commands, plugin settings und portable secrets

</details>


---

## Aus dem Quellcode starten

**Voraussetzungen:** Rust-Toolchain (Edition 2024) und eine Desktop-Umgebung, die GPUI ausführen kann.

```sh
cargo run
TAIM_RENDER_PROFILE=compatibility cargo run
./scripts/build/build-cli.sh
./scripts/build/build-agent.sh
```

### Aufbau

Auf dem Desktop laufen Oberfläche, Terminalsitzungen und SSH im selben Rust-Prozess. Der optionale Remote-Agent und die Plattformhilfsprogramme laufen separat. Der Terminalemulator verarbeitet die Ausgabe von PTY oder SSH für die gemeinsame GPUI-Zeichenfläche. Die Browserversion nutzt denselben Emulator, dieselbe Zeichenfläche und dieselbe Arbeitsbereichsoberfläche, aber eigene Transportwege.

`NodeRouter` verteilt Verbindungen aus dem DashMap-Pool `SshConnectionRegistry`. Terminalbereiche, SFTP, Weiterleitungen und Editor teilen eine Verbindung je Server, außer ein Terminal nutzt eine eigene. Die Zustände sind `connecting → active → idle → link_down → reconnecting`. Bei Sprunghost-Ausfall wechseln nachgelagerte Server zu `link_down`. Jede Weiterleitungsregel besitzt einen Listener. Nach Wiederverbindung werden SFTP-Sitzungen neu bezogen; Vorgänge der alten Verbindung werden nie stillschweigend übertragen.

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

Weiterlesen (Englisch): [Entwicklungsleitfaden](../../docs/development/README.md), [Crate-Übersicht](../../docs/development/crate-map.md) und [Architektur](../../docs/user-guide/en/architecture.md).

---

Mit Nix verwenden Sie `nix build .#taim`, `nix run .` oder `nix develop`.

---

## CLI

Die Headless-CLI `taim` funktioniert ohne gestartete App und eignet sich für Automatisierung, CI und Diagnosen.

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

### Kommandozeilenwerkzeug

Installieren Sie `taim` unter **Einstellungen → Allgemein → CLI Companion**. Es teilt die App-Konfiguration für Prüfung, Skripte und Sicherung ohne Fenster oder öffnet neue Tabs aus einer Shell. Änderungen lassen sich mit `--dry-run` planen, gelten erst mit `--yes` und behalten eine Rückrollsicherung.

```bash
taim terminal --cwd ~/project
taim doctor --strict
taim connections search prod
taim forwards list --format json
taim oxide export ./profile.taim --connection prod --password-stdin
```

Shell-Vervollständigung für Bash, Zsh, Fish, PowerShell und Elvish. Alle Befehle stehen im [CLI-Handbuch (Englisch)](../../docs/user-guide/en/cli.md).

---

<a id="install"></a>

---

## Technik

| Ebene | Technologie | Hinweise |
|---|---|---|
| Benutzeroberfläche | GPUI (Zed) | GPU-beschleunigter Immediate Mode, vollständig in Rust |
| Laufzeit | Tokio + DashMap | Asynchrone Laufzeit und nebenläufige Maps |
| SSH | russh (`ring`) | Kein OpenSSL/libssh2 im SSH-Stack; SSH Agent |
| Terminal | portable-pty + alacritty_terminal | Lokale PTYs, Terminalemulation, Sixel- und Kitty-Grafik |
| Plugins | Wasmtime/WASI und Prozesspfade | Manifest-only, kontrollierte WASM-Host-Aufrufe sowie ausdrücklich vertrauensbedürftige lokale Prozesse |
| KI und Suche | SSE + BM25 + HNSW | Anbieter-Streaming, CJK-Bigramme und RRF-Fusion |
| Editor | tree-sitter (Syntax), eigener Puffer | Mehrsprachig, SFTP-gestützt |
| Verschlüsselung | ChaCha20-Poly1305 + Argon2id | AEAD + speicherintensive KDF (256 MB) |
| i18n | oxideterm-i18n | Eingebauter Loader, 11 ausgelieferte Sprachen |

---

## Sicherheit

| Thema | Umsetzung |
|---|---|
| Gespeicherte Zugangsdaten | macOS Keychain / Windows Credential Manager / libsecret |
| Geheimnisse im Speicher | Geheimnistragende Typen und temporäre Puffer verwenden an unterstützten Besitzgrenzen `zeroize` / `Zeroizing` |
| Diagnosen | Support-Ausgaben bevorzugen strukturierte Metadaten und redigierte Hinweise statt geheimnistragender Nutzdaten |
| KI-Kontext | Nachrichten an Anbieter durchlaufen eine Redigierung für Zugangsdatenmuster; Workspace-Kontext und Aktionen bleiben unter Nutzerkontrolle |
| `.taim` | ChaCha20-Poly1305 + Argon2id |
| CLI-Schreibzugriffe | dry-run plans, `--yes` guards, rollback backups |
| Host-Schlüssel | TOFU mit `~/.ssh/known_hosts`, unerwartete Änderungen werden abgelehnt |
| Plugins | Manifest-only, kontrollierte WASM-Host-API und vertrauensabhängige lokale Prozesse |

## Datenschutz und Sicherheit

- Passwörter und Schlüssel liegen im Systemschlüsselbund (macOS Keychain, Windows Credential Manager oder libsecret unter Linux). KI-Schlüssel werden nicht protokolliert.
- Geheimnisse im Speicher werden beim Freigeben mit zeroize gelöscht.
- Host-Schlüssel werden bei Erstkontakt vertraut und mit `~/.ssh/known_hosts` geprüft; geänderte Schlüssel werden abgelehnt.
- Text an KI-Anbieter durchläuft zuerst die Maskierung von Zugangsdaten.
- Sitzungsaufzeichnung ist standardmäßig aus, lokal verschlüsselt, nicht Teil der Cloud-Synchronisierung und erfasst keine Tastatureingaben.
- Benachrichtigungen und Audit sind standardmäßig aus. Nach Aktivierung bleiben Daten lokal, sensible Details verschlüsselt; erfasst werden nur Vorgänge innerhalb Taims.
- `.taim`-Pakete nutzen ChaCha20-Poly1305 mit Argon2id-Schlüsselableitung (256 MB Speicher, 4 Iterationen).

---

<a id="build-from-source"></a>

---

## Hinweis zur rechtmäßigen Nutzung

Taim ist unter GPL-3.0-only ohne zusätzliche Lizenzbeschränkungen lizenziert. Greifen Sie bei der Nutzung nur auf Systeme, Netzwerke und Geräte zu, die Ihnen gehören oder für die Sie eine ausdrückliche Zugriffsberechtigung besitzen, und beachten Sie das geltende Recht. Verwenden Sie Taim nicht für unbefugte Zugriffe, Dienststörungen oder zur Umgehung von Zugriffskontrollen.

---

## Beiträge

Beiträge zu Code, Dokumentation, Übersetzungen, Plugins, Tests und Fehlerberichten sind willkommen. Größere Änderungen oder klar begrenzte Korrekturen sollten zuerst in einem Issue abgestimmt werden.

```sh
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
```


---

## Support und Wartung

Reproduzierbare Bug Reports und Regressionen mit redigierten Diagnosen werden priorisiert. Feature Requests werden nach Umfang, Sicherheit und Ausrichtung auf Taims Remote-Server-Workspace-Richtung bewertet.

<p align="center">
  <a href="https://github.com/AnalyseDeCircuit/oxideterm/stargazers">
    <img src="https://img.shields.io/github/stars/AnalyseDeCircuit/oxideterm?style=social" alt="GitHub stars">
  </a>
</p>

Wenn Taim Ihrem Workflow hilft, machen GitHub Star, Reproduktion, Übersetzungskorrektur oder Plugin das Projekt leichter weiterzuführen.


---

## Links

- [LINUX DO](https://linux.do/)


---

## Lizenz

**GPL-3.0-only**. Ausführliche Hinweise zu Drittanbietern stehen in [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md); zusätzliche Hinweise enthält [`NOTICE`](../../NOTICE).

---

## Danksagung

Danke an `russh`, `GPUI`, `alacritty_terminal`, `portable-pty`, `wasmtime` und `tree-sitter`.
