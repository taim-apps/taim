<h1 align="center">⚡ Taim</h1>

<p align="center">
  <strong>Spazio di lavoro operativo nativo con IA per server remoti — app nativa in Rust puro</strong>
  <br>
  Terminali SSH, Mosh, Telnet, seriali, RDP/VNC, SFTP, inoltro porte e modifica leggera in uno spazio di lavoro nativo.
  <br>
  Rendering su GPU. Gratis. Nessun account necessario.
  <br>
  <strong>Senza Electron. Senza WebView incorporata. Senza telemetria. Senza abbonamento. BYOK prima di tutto. SSH puro in Rust senza OpenSSL/libssh2.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-2.0.30-blue" alt="Versione">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="Piattaforma">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="Licenza">
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange" alt="Rust 2024">
  <img src="https://img.shields.io/badge/ui-GPUI-green" alt="GPUI">
</p>

<p align="center">
  <sub>Open source, local-first e renderizzato su GPU con GPUI.</sub>
</p>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.zh-Hans.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.es.md">Español</a> | <a href="README.it.md">Italiano</a> | <a href="README.pt-BR.md">Português</a> | <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <img src="../../docs/media/taim-native-hero.png" alt="Panoramica delle funzioni di Taim" width="920">
</p>

[![Download](https://img.shields.io/github/downloads/AnalyseDeCircuit/oxideterm/total)](https://github.com/AnalyseDeCircuit/oxideterm/releases)

[**Scarica**](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest) ·
[**Documentazione**](https://oxideterm.app) ·
[**Registro delle modifiche**](../../.github/release-notes/stable-changelog.md) ·
[**Segnala un problema**](https://github.com/AnalyseDeCircuit/oxideterm/issues) ·
[**Gruppo WeChat**](https://github.com/AnalyseDeCircuit/oxideterm/issues/752) ·
[**Community LINUX DO**](https://linux.do/)

> **Note — Taim is a fork.** This project is distributed by **Lytton** (China) as an independent product named **Taim**. It is derived from the upstream open-source project **OxideTerm** (original author **AnalyseDeCircuit**), licensed under **GPL-3.0-only**. The GPL-3.0 license text continues to govern every copy of this distribution. See [`LEGAL.md`](../../LEGAL.md) for the user-facing legal notice and see [`FORK.md`](../../FORK.md) for the project-level fork manifest covering upstream attribution, downstream redistribution obligations, trademarks, and issue triage. The upstream repository is at <https://github.com/AnalyseDeCircuit/OxideTerm>; Taim source is published at <https://gitee.com/lyttonlee/taim-app>.

---

## Cos’è Taim

Taim è uno spazio di lavoro open source per SSH e operazioni remote. Terminali, file, port forwarding, strumenti host e desktop remoti restano in un unico spazio.

**Cosa puoi fare:**

- Gestire SSH, Mosh, Telnet, seriale, RDP/VNC, SFTP, port forwarding, shell locali e modifica leggera in un unico spazio di lavoro
- Mantenere attivo il lavoro remoto durante brevi interruzioni di rete con la riconnessione Grace Period
- Chiedere a Taim Copilot di esaminare le sessioni attive ed eseguire azioni approvate tramite il tuo provider AI

Connessioni e dati operativi rimangono sotto il tuo controllo. Taim Copilot usa il tuo provider AI e non richiede un account.

---

<details>
<summary><b>Memoria a confronto con Taim 1.x</b></summary>

Memoria a riposo prima e dopo il passaggio da Tauri (1.x) a GPUI nativo (2.0). I dati di 1.x includono i processi WebView.

| Piattaforma | 1.x (Tauri) | 2.0 (nativo) | Riduzione |
|---|---:|---:|---:|
| macOS | 318.7 MB | 81.3 MB | 74% |
| Windows | 182.4 MB | 23.5 MB | 87% |

![Memoria a riposo di Taim 1.x e 2.0 nei monitor dei processi](../../docs/screenshots/oxideterm-memory-comparison.png)

</details>

---

## Perché Taim?

| Se per te conta… | Taim offre… |
|---|---|
| Un nodo remoto, molti strumenti | Terminale, SFTP, port forwarding, RDP/VNC, trzsz, IDE nativo, monitoraggio e Taim Copilot AI restano nello stesso workspace |
| Un’app desktop senza Electron né WebView incluso | GPUI disegna l’interfaccia direttamente su una superficie GPU, senza distribuire un runtime browser |
| Flussi operativi local-first | SSH, Telnet, SFTP, forwarding, RDP/VNC, shell locale, terminali seriali e configurazione funzionano senza registrazione |
| Taim Copilot AI con le tue chiavi invece di crediti di piattaforma | Taim Copilot usa il tuo endpoint OpenAI, Anthropic, Gemini, Ollama o compatibile OpenAI, con MCP, RAG, controlli di ragionamento specifici per provider e azioni approvate del workspace |
| Stabilità della riconnessione | Grace Period verifica la vecchia connessione per 30 s prima di sostituirla, così le applicazioni TUI resistono a brevi cadute di rete |
| SSH Rust puro e sicurezza delle credenziali | Lo stack SSH usa `russh` + `ring` senza OpenSSL/libssh2; le credenziali salvate usano il portachiavi di sistema e i pacchetti `.taim` usano ChaCha20-Poly1305 + Argon2id |


---

## Screenshot

Le schermate mostrano i flussi di terminale, file, modifica e forwarding di Taim.

Le schermate mostrano connessioni, porte in ascolto, file e contenuti dell’editor di esempio.

### Schermata iniziale

Riapri una connessione salvata, apri un terminale locale o importa connessioni dalla schermata iniziale.

![Schermata iniziale di Taim con connessioni salvate e azioni rapide](../../docs/screenshots/welcome.png)

### Area di lavoro mista

Un terminale SSH, un terminale locale, note Markdown e SFTP nella stessa scheda. Combina pagine di server diversi e del tuo computer in un massimo di 16 pannelli.

![Area di lavoro a quattro pannelli con SSH, un terminale locale, note e SFTP](../../docs/screenshots/mixed-workspace.png)

### Gestore delle sessioni

Organizza le connessioni salvate in gruppi e importale dalla configurazione SSH o da altri client.

![Gestore delle sessioni con connessioni dimostrative raggruppate](../../docs/screenshots/session-manager.png)

### Terminale

Una sessione SSH. La barra laterale elenca gli strumenti del server: altri terminali, SFTP, IDE e inoltro porte.

![Terminale SSH con output a colori e azioni di connessione nella barra laterale](../../docs/screenshots/terminal/SSHTERMINAL.png)

### File

Cartelle locali e remote affiancate, con la coda dei trasferimenti sotto.

![Gestore SFTP a due pannelli con coda dei trasferimenti](../../docs/screenshots/sftp/sftp.png)

### IDE

Apri un progetto remoto e modificane i file nelle schede.

![Progetto remoto nell’IDE integrato](../../docs/screenshots/miniIDE/miniide.png)

### Inoltro porte

Taim elenca le porte in ascolto sul server. Inoltrale con un clic o usa un inoltro rapido per strumenti come Jupyter.

![Schermata di inoltro con opzioni rapide e l’elenco delle porte in ascolto sul server](../../docs/screenshots/PORTFORWARD/PORTFORWARD.png)

### Desktop remoto

Apri un desktop RDP in una scheda. I controlli in basso permettono di regolare le dimensioni dello schermo o riconnettersi.

![Desktop RDP nell’area di lavoro di Taim](../../docs/screenshots/rdp-desktop.png)

### Gestore dei plugin

Gestisci i plugin installati e sfoglia il catalogo.

![Gestore dei plugin con elenco di quelli installati e filtri per categoria](../../docs/screenshots/plugin-manager.png)

### Sincronizzazione cloud

Controlla lo stato e la cronologia della sincronizzazione cifrata sul tuo server.

![Panoramica della sincronizzazione con versioni e attività recenti di esempio](../../docs/screenshots/cloud-sync.png)

<details>
<summary><b>Guarda come modificare un file in un container Docker</b></summary>

![Modifica e salvataggio di un file in un container Docker con Taim](../../docs/media/container-file-edit.gif)

</details>


---

## Pensato per le operazioni remote

Taim mantiene connessioni, file, forwarding, strumenti host, automazione e contesto AI in uno spazio Rust. Gli strumenti condividono la stessa identità server e lo stesso ciclo di sessione.

| Aspetto | Approccio con browser incluso | Taim |
|---|---|---|
| **Rendering** | Motore browser e layout web | GPUI su una superficie GPU |
| **Flusso dati del terminale** | WebSocket → ciclo eventi JS → xterm.js | Input Rust → mutazione di `TerminalState` → rendering GPUI |
| **Ciclo di vita della connessione** | Diviso tra frontend e backend | Un’unica pipeline nel processo per connessione e riconnessione |
| **Contesto AI** | Copiato tramite un bridge applicativo | Creato dal workspace attivo con approvazione dell’utente |
| **Runtime dei plugin** | Ambiente di script del browser | Percorsi manifest-only, WASM con capacità limitate e processi che richiedono fiducia esplicita |
| **CLI** | Richiede l’app desktop in esecuzione | Binario autonomo con collegamento diretto ai crate |
| **Confine di runtime** | Wrapper desktop più runtime browser | Processo nativo senza runtime browser incorporato |


---

## Funzioni

| Categoria | Funzioni |
|---|---|
| **Gestore delle sessioni e importazioni** | Cerca, ordina, raggruppa e annida le connessioni salvate con tag, colori, icone e note; importa da `~/.ssh/config` (inclusi `Match`, `ProxyJump` e `RemoteCommand`) o da SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell e XTerminal con anteprima prima del salvataggio; gli host importati restano allineati al file di configurazione, e le connessioni salvate possono essere esportate di nuovo |
| **Versione portatile e canali di installazione** | Installer Windows per x64/ARM64 e archivi portatili `.zip`, DMG e archivi `.app` per macOS, AppImage, `.deb` e `.rpm` per Linux; le risorse della release includono firme e un `sha256sums.txt` di verifica, e le build Nix sono disponibili con `nix build .#taim` |
| **Barra dei comandi e completamento** | Barra inferiore con input multilinea, cronologia, completamento integrato e personalizzato, comandi rapidi raggruppati e fissabili, e piegamento dei comandi che conserva il codice di uscita |
| **Terminale e connessioni** | Shell locali, SSH, Mosh, Telnet, seriale, pannelli, modalità di input libero, registri di sessione configurabili, modalità di controllo nativa tmux -CC con layout dei pannelli e separatori trascinabili, gruppi di broadcast con nome, invio avanzato a più destinazioni, percorsi multi-hop e riconnessione stabile |
| **File e modifica remota** | SFTP, code di trasferimento, preferiti, scritture sicure, alberi di progetto e modifica a schede |
| **Forwarding e rete** | Forwarding locale, remoto e SOCKS5 dinamico, regole salvate e debug dei socket |
| **Operazioni host e desktop remoto** | Monitoraggio, processi, servizi, log, porte, attività, dischi, pacchetti, container, tmux, RDP e VNC |
| **Taim Copilot e automazione** | Provider AI propri, MCP, RAG locale, Agent Skills, azioni approvate, sincronizzazione cifrata e CLI |
| **Estensioni e personalizzazione** | Plugin manifest-only, WASM e di processo, schede personalizzate, comandi rapidi, temi, sfondi, scorciatoie e 11 lingue |

---

## Dettaglio delle funzionalità

Le voci segnate *(plugin)* si installano dal marketplace dei plugin nell’app.

### Spazio di lavoro

- Gestore sessioni con ricerca, ordinamento, gruppi, importazione/esportazione, gruppi annidati, etichette, colori, icone e note
- Importazione da `~/.ssh/config` con blocchi `Match`, catene `ProxyJump` e `RemoteCommand`; host importati mantenuti aggiornati
- Importazione da SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell e XTerminal (SSH), con anteprima prima del salvataggio
- Filtri delle schede: tutte, pagine globali, terminali locali o un server; le sessioni nascoste restano attive
- Fino a 16 pannelli per scheda combinando terminali, SFTP, IDE, inoltri, note, impostazioni e desktop remoti
- Finestre separate: sposta una scheda in una finestra propria e riportala indietro senza interrompere le sessioni
- Disponi 2–16 terminali aperti in una griglia senza riconnetterli
- Tavolozza comandi per azioni e connessioni salvate, e modalità Zen per concentrarsi su una pagina
- Profili di terminale locale con shell, cartella iniziale e icona proprie
- Ripristino di spazio di lavoro, dimensioni, schermo intero e posizione sui monitor all’avvio

### Terminale

- Rilevamento delle shell locali: Unix, Prompt dei comandi, Windows PowerShell, PowerShell Core, Git Bash e Nushell
- Pannelli con separatori trascinabili; quelli locali nuovi ereditano la cartella di lavoro
- Ricerca con regex, maiuscole/minuscole e query multilinea, indipendente per pannello
- Integrazione Bash, Zsh, Fish, Nushell e PowerShell: cartelle, codici di uscita e marcatori comandi, installabile sui server dall’app
- Comprimi l’output dei comandi terminati conservandone lo stato di uscita
- Barra comandi con inserimento su più righe, cronologia, completamento dei comandi integrato e personalizzato e comandi rapidi
- Suggerimenti approssimati dalla cronologia e cronologia persistente per connessione opzionale
- Modalità di digitazione libera per modificare il comando attuale con il mouse
- Modifica gli incolli multilinea prima dell’invio, con annullamento e rimozione dei delimitatori dei blocchi di codice
- Trigger su testo o regex: invia input, esegui comandi rapidi, avvia programmi o crea azioni cliccabili dai risultati
- Colori semantici per output senza stile: errori, stati Git, permessi, indirizzi e date; evidenziazione per parole e regex
- URL e percorsi cliccabili, timestamp per riga al millisecondo e indicatori di output non letto nelle schede
- Grafica Sixel e Kitty, incluse animazioni Kitty
- Controllo nativo `tmux -CC` con disposizione dei pannelli e separatori trascinabili
- Gruppi di input sincronizzato e invio di testo o esadecimale con ritmo, intervalli e ripetizioni
- Comandi rapidi con gruppi, elementi fissati, parametri testuali, a scelta o segreti e regole di visibilità per host
- Log di sessione con modelli di nomi, limiti di dimensione e conservazione, ANSI opzionale; registrazioni `.cast` con lettore integrato
- Copia, taglia e incolla sulle selezioni di Vim, Neovim o Emacs, localmente e nelle sessioni SSH supportate
- Sequenze Backspace/Delete e codifiche del testo per connessione

### Connessioni

- Accesso SSH con password, chiavi private, certificati OpenSSH, chiavi gestite, agente SSH, richieste interattive da tastiera o Kerberos
- Agente SSH rilevato o endpoint personalizzato (`SSH_AUTH_SOCK` su macOS/Linux, `\\.\pipe\openssh-ssh-agent` su Windows), e inoltro agente
- Chiavi Ed25519, RSA ed ECDSA, cifratura ChaCha20-Poly1305 e AES-GCM, ordine algoritmi regolabile e compatibilità con server datati
- Codici TOTP generati e inseriti a richieste corrispondenti, sul server o su qualsiasi host di salto
- Chiavi FIDO (`ed25519-sk`, `ecdsa-sk`) con richieste di PIN e tocco *(plugin)*
- Catene di host di salto con accessi separati, proxy HTTP CONNECT/SOCKS5 e ProxyCommand
- Riconnessione con periodo di tolleranza: ripristina inoltri, riprende trasferimenti e riapre file dell’editor sulla nuova connessione
- Connessione condivisa per server o autenticazione separata per ogni nuovo terminale
- Inoltro X11 attendibile o non attendibile
- Connessioni temporanee senza salvataggio e link `ssh://`, `telnet://`, `mosh://`, `rdp://` e `vnc://` che aprono l’app
- Mosh con previsione adattiva dell’eco locale *(plugin)*
- Telnet con negoziazione opzioni, proxy e fine riga configurabile
- Seriale: baud, bit dati, parità, bit di stop, controllo flusso, input/output esadecimale e controlli Break, DTR e RTS
- Terminali Bluetooth LE tramite Nordic UART Service o caratteristiche GATT personalizzate

### File e trasferimenti

- Gestore locale/remoto a due pannelli con preferiti, completamento percorsi e viste elenco o albero
- Segnalibri abbinati locali/remoti per connessione
- Coda parallela con limiti di velocità, tempo residuo, pausa, ripresa e nuovi tentativi; SFTP interrotti ripristinati in pausa dopo riavvio
- Sovrascrivi, salta o rinomina nei conflitti, per un file o tutti
- SFTP con ripiego automatico su SCP se manca il sottosistema SFTP
- Connessioni SFTP autonome e trasferimenti server-server tramite l’app
- FTP e FTPS esplicito
- Trascina file nel terminale SSH per caricarli nella sua cartella corrente
- `trz`/`tsz` (trzsz) e `rz`/`sz` (ZMODEM) dalla shell remota; XMODEM, YMODEM e ZMODEM sulle connessioni seriali
- Anteprime di testo, codice, Markdown, immagini, audio, video, esadecimale e font
- Visualizzatori PDF, SQLite, certificati e binari *(plugin)*
- Dal terminale alla stessa cartella SFTP e invio della cartella SFTP al terminale

### Editor e IDE

- IDE remoto via SFTP, semplici comandi shell o agente remoto con indice simboli, completamento e controllo modifiche dei file
- Converti un terminale inattivo in IDE con lo stesso utente, contenitore e cartella
- Schede, albero con selezione multipla, ricerca nel progetto e sostituzione con regex e gruppi di cattura
- File fino a 100 MiB conservando codifica, BOM e fine riga
- Salvataggi sicuri con conflitti e salvataggio automatico opzionale al cambio scheda
- Ripristino dei file aperti e modifiche non salvate dopo riavvio
- Viste Git per rami, worktree, staging, cronologia, commit avanti/indietro e stati merge/rebase
- Rilevamento ed esecuzione delle attività del progetto
- Evidenziazione integrata per 15 linguaggi e oltre 20 aggiuntivi via plugin *(plugin)*
- Anteprima Markdown con tabelle, formule e note a piè di pagina

### Inoltro porte e rete

- Inoltri locali, remoti e dinamici SOCKS5, con regole salvate avviabili con la connessione
- Rilevamento delle porte in ascolto e inoltro con un clic
- Tunnel SSH autonomi senza terminale, avviabili anche con l’app
- Ripristino degli inoltri alla riconnessione; le regole fermate manualmente restano ferme
- Proxy globale e certificati fidati del sistema, incluse CA aziendali, per le richieste dell’app
- Topologia delle connessioni e debug occasionale dei socket

### Desktop remoto

- RDP e VNC con tastiera, mouse, appunti, scala e riconnessione *(plugin)*
- RDP su più monitor con profili di qualità rete *(plugin)*
- VNC tramite VeNCrypt TLS *(plugin)*
- RDP e VNC tramite host di salto SSH *(plugin)*
- Applicazioni WSLg nel visualizzatore integrato (Windows)

### Strumenti host

- Su macchina locale e qualsiasi server SSH
- CPU, memoria, swap, dischi, rete, carico e latenza con grafici storici
- Processi (segnali, pausa/ripresa, nice), servizi (systemd, launchd, BSD, Windows), attività pianificate e pacchetti; aggiornamenti e disinstallazioni winget su Windows
- Log con preset e monitoraggio continuo, porte in ascolto con avvisi di esposizione e filesystem con avvisi di spazio insufficiente
- Container Docker: stato, porte, avvio, arresto, riavvio e log
- Monitoraggio GPU/NPU per NVIDIA, AMD ROCm, Hygon DCU, Huawei Ascend, Intel XPU, Moore Threads MUSA e Cambricon
- Sessioni tmux, Zellij e Herdr: collega, crea, dividi e rinomina
- Dashboard del pool e della matrice connessioni; latenza SSH nella barra del terminale

### IA Taim Copilot

- OpenAI (Responses API inclusa), Anthropic, Gemini, DeepSeek, xAI Grok, Xiaomi MiMo, Ollama o endpoint compatibili OpenAI, con regolazione dello sforzo di ragionamento
- Contesto da terminali, file e impostazioni selezionati; strumenti per comandi, programmi interattivi, modifica file e trasferimento dati
- Modalità sola lettura, predefinita o senza approvazione, permessi per categoria, politiche comandi e revisione aggiuntiva per azioni distruttive o credenziali
- Immagini allegate, ramificazioni delle conversazioni, modifica messaggi e richieste successive in coda
- Sottoagenti paralleli, attività in background e ripresa dopo interruzioni
- Codex e Claude Code via ACP; avvio di OpenCode, Antigravity, Cursor, Grok Build, GitHub Copilot CLI, Qwen Code e Kimi CLI *(plugin)*
- Server MCP via stdio, Streamable HTTP o SSE precedente
- Controllo MCP esterno per usare connessioni salvate da editor e altri strumenti IA, con permessi revocabili per gruppo
- [Agent Skills](../../docs/agent-skills.md) (`SKILL.md`) con completamento `/skill-name`
- Note Markdown con ricerca BM25 e vettoriale HNSW, tokenizzazione CJK e diagrammi Mermaid nelle anteprime

### Sicurezza

- Blocco con Touch ID (macOS) o Windows Hello (Windows), mantenendo le connessioni attive
- Password sudo/su salvate proposte alle richieste, limitate a macchina locale, connessione o schema host; TOTP opzionale per richieste in due passaggi
- Audit con filtri, conservazione ed esportazione JSON o CSV
- Registrazioni cifrate con riproduzione, ricerca temporale e velocità regolabile
- Revisione dei permessi prima di attivare ogni plugin

### Sincronizzazione e backup

- WebDAV, archiviazione compatibile S3 (Alibaba Cloud OSS incluso), repository Git, GitHub Gist, Dropbox, OneDrive, Google Drive o HTTP JSON
- Scegli cosa sincronizzare, unisci modifiche tra dispositivi e risolvi ogni conflitto
- Backup per ripristino e recupero da sincronizzazioni interrotte
- Pacchetti `.taim` cifrati per connessioni, inoltri, impostazioni, comandi rapidi e chiavi; salta, rinomina, sostituisci o unisci all’importazione
- Modalità portatile da una cartella con archivio chiavi cifrato proprio
- Aggiornamenti nell’app tramite canali stabile o beta

### Personalizzazione

- Aspetto chiaro, scuro o di sistema, temi separati per app e terminale ed editor di temi
- Sfondi con immagini, animazioni e video; effetti di nebbia, particelle, meteore e caustiche acquatiche e pacchetti multimediali aggiuntivi *(plugin)*
- Opacità e stili degli angoli delle finestre
- Liste di font con caratteri CJK dedicati, legature e pesi, e tipografia separata per l’editor
- Scala interfaccia, stile cursore, spazi interni e animazioni
- Scorciatoie personalizzate e impostazioni ricercabili e riordinabili
- 11 lingue di interfaccia, input IME e testo bidirezionale

### Plugin

| Tipo | Esecuzione | Accesso |
|---|---|---|
| **Manifesto** | Estensione dichiarativa | Nessuno; non esegue codice |
| **WASM** | Wasmtime/WASI o processo ausiliario | Solo capacità autorizzate dall’host |
| **Processo** | Normale programma locale | Accesso di un programma locale; nessuna sandbox del sistema operativo |

Installa plugin di processo solo da fonti fidate. Quelli per Taim 1.x possono comparire nell’elenco, ma 2.x non li esegue.

---

<div align="center">

<a href="../../docs/media/ai-terminal-demo.mp4">
  <img src="../../docs/media/ai-terminal-demo.gif" alt="Taim Copilot apre un terminale dentro Taim" width="920">
</a>

*Taim Copilot segue una richiesta dell’utente e apre un terminale dentro Taim.*

</div>

---

## Installazione

[Scarica l’ultima versione](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest)

| Sistema operativo | x64 | ARM64 |
|---|---|---|
| **macOS** | DMG (Intel) | DMG (Apple Silicon) |
| **Windows** | Programma di installazione (`.exe`) · Portatile (`.zip`) | Programma di installazione (`.exe`) · Portatile (`.zip`) |
| **Linux** | AppImage · `.deb` · `.rpm` | AppImage · `.deb` · `.rpm` |

La pagina della versione include archivi portatili, firme e `sha256sums.txt` per verificare il download.

### macOS

Se installi il DMG manualmente e Gatekeeper blocca l'app, rimuovi il flag di quarantena:

```bash
xattr -cr /Applications/Taim.app
```

### Windows

Se avvii manualmente il programma di installazione `.exe` e SmartScreen mostra un avviso, scegli **Ulteriori informazioni → Esegui comunque**.

### Linux

```bash
# AppImage
chmod +x Taim_*_linux_*.AppImage && ./Taim_*_linux_*.AppImage

# Debian / Ubuntu
sudo dpkg -i Taim_*_linux_*.deb && sudo apt-get install -f

# Fedora / RHEL-compatible
sudo dnf install ./Taim_*_linux_*.rpm

```

### Se la finestra non viene disegnata

Imposta `TAIM_RENDER_PROFILE=compatibility` nell’ambiente e riavvia Taim.

### Primi passi

1. Apri il **gestore sessioni** e aggiungi un server, o importa host da `~/.ssh/config`.
2. Connettiti per aprire un terminale.
3. Dallo stesso server, apri SFTP, inoltri o IDE.
4. Per Taim Copilot, aggiungi un fornitore IA nelle **Impostazioni**.

---

Per compilare dal codice sorgente, consulta la sezione « Esegui dal codice sorgente » qui sotto.

---

## Architettura

Taim rimuove il bridge WebView e mantiene terminale, SSH, Telnet, RDP, VNC, SFTP, forwarding, IDE, AI, plugin e CLI in una architettura Rust-native. I dettagli completi sono conservati sotto.

<details>
<summary><strong>Architettura, internals SSH, shell GPUI, riconnessione, AI, plugin e altro</strong></summary>
<br>

### Architettura — nucleo nello stesso processo, senza bridge WebView

```text
GPUI Render Loop
  WorkspaceApp / Tab surfaces / GPUI views
        │ nel processo Arc<> / async
Domain Crates
  NodeRouter → SshConnectionRegistry
  TerminalState ← SSH PTY channel
  SftpSession / ForwardingRuntime / IdeWorkspace
  Ai/ACP Entities / CloudSync / Plugin Runtimes
```

Non c'è confine di serializzazione tra UI e backend SSH/terminal. I byte del terminale modificano direttamente `TerminalState`; GPUI legge lo stato ed emette draw call GPU.

### SSH puro Rust — russh (ring)

- **Niente OpenSSL/libssh2 nello stack SSH** — `ring` fornisce la crittografia SSH
- SSH2 completo: key exchange, channels, sottosistema SFTP, inoltro porte
- ChaCha20-Poly1305 / AES-GCM, chiavi Ed25519/RSA/ECDSA
- SSH Agent su Unix (`SSH_AUTH_SOCK`) e Windows (`\\.\pipe\openssh-ssh-agent`)
- ProxyJump multi-hop con autenticazione indipendente per ogni hop

### Smart Reconnect con Grace Period

1. Rilevare SSH keepalive timeout senza JavaScript timer throttling
2. Creare snapshot di pannelli terminale, trasferimenti SFTP, forwards e file IDE
3. Sondare la vecchia connessione per 30 secondi di Grace Period, così le TUI possono sopravvivere ai cambi rete
4. Se il recupero fallisce, riconnettere, ripristinare i forwards, riprendere o ritentare i trasferimenti secondo la strategia e riaprire i file IDE

Pipeline: `queued → snapshot → grace-period → ssh-connect → await-terminal → restore-forwards → retry-or-resume-transfers → restore-ide → verify → done`

### Pool di connessioni SSH e routing per nodo

- In modalità predefinita, una connessione SSH fisica può servire terminali, SFTP, inoltri porte e IDE; il terminale può usare una connessione dedicata quando la policy lo richiede
- Ogni connessione passa per `connecting → active → idle → link_down → reconnecting`
- La UI indirizza `nodeId`; `NodeRouter` risolve atomicamente il `connectionId` attivo
- `NodeRuntimeStore` conserva lo stato runtime dei nodi ed esporta snapshot della topologia; gli helper del workspace scrivono gli snapshot in `session_tree.json` e ricostruiscono gli handle attivi all’avvio
- Il fallimento di un jump host propaga `link_down` ai nodi downstream

### Taim Copilot AI

Taim Copilot resta BYOK prima di tutto, con costruzione del contesto dentro il processo:

- Fornitore: OpenAI, Anthropic, Gemini, Ollama o qualsiasi punto di accesso OpenAI-compatible
- MCP: transport stdio e SSE, tool discovery e invocation
- RAG: BM25 full-text, indice vettoriale HNSW, Reciprocal Rank Fusion, tokenizer CJK bigram
- I messaggi inviati ai provider passano attraverso la rimozione dei pattern di credenziali; contesto e azioni del workspace restano sotto il controllo dell’utente
- Le chiavi API sono conservate nel portachiavi di sistema ed escluse intenzionalmente dai log strutturati e dai messaggi del nucleo desktop

### Shell desktop GPUI

La UI è disegnata direttamente con GPUI, senza pipeline DOM/CSS/JavaScript:

- Tipi di tab dello spazio di lavoro: terminali locali, SSH, Telnet, seriali, RDP, VNC, SFTP, IDE, Forwards, Settings, plugin, Topology e altro
- Binary pane tree con divider trascinabili, fino a quattro panes per tab terminale
- Command palette, scorciatoie globali e sidebars costruite con primitive GPUI
- Immediate-mode rendering reagisce allo stato Rust senza round-trip di serializzazione

### Stato del terminale e rendering

Il rendering del terminale viene prima modellato come stato Rust e poi disegnato da GPUI:

- L’output PTY entra in `TerminalState`; scrollback, cursore, selezione, marks e stato di ricerca restano in Rust
- La politica di rendering può passare tra Boost, Normal e Idle senza aspettare un browser ciclo eventi
- Le grafiche Sixel e Kitty sono tracciate come asset del terminale, non come DOM nodes o canvas overlays
- Pannelli divisi condividono lo stesso spazio di lavoro modello di stato, quindi ripristino scheda e reconnect possono snapshotare insieme la topologia del terminale

### Workspace SFTP e IDE

I file remoti fanno parte dello stesso node spazio di lavoro, non di una funzione separata:

- Le sessioni SFTP sono risolte tramite `NodeRouter` e portano una generazione di connessione; reconnect può acquisire di nuovo una sessione valida, ma un’operazione della vecchia generazione non viene mai sostituita silenziosamente da una nuova connessione
- Le coda trasferimentis tracciano direction, progress, retry state e speed limits indipendentemente dai file panes visibili
- Le tab IDE tengono insieme dirty buffers, remote paths, conflict state e restore metadata
- Quando il backend lo supporta, le scritture remote usano staged/atomic behavior per evitare partial writes nei normali edit flow

### Plugins, CLI e diagnostics

Estensioni e superfici di supporto seguono confini espliciti definiti in Rust:

- I plugin supportano percorsi manifest-only, WASM e processi normali. WASM usa il runtime Wasmtime/WASI integrato; i plugin di processo sono processi locali senza sandbox del sistema operativo.
- La CLI linka direttamente crate di dominio per doctor, settings, connections, forwards, portable bundles, backups e reports
- Diagnostica preferisce conteggi, percorsi, flag funzionali e indizi redatti rispetto a payload grezzi con segreti
- I CLI flows mutanti usano dry-run plans, `--yes` guards e rollback backups quando applicabile

### Port forwarding — Lock-Free I/O

- Local `-L`, Remote `-R`, Dynamic SOCKS5 `-D`
- Un singolo task `ssh_io` possiede ogni SSH Channel ed evita `Arc<Mutex<Channel>>`
- Auto-restore al reconnect, notifica di terminazione e timeout inattività

### trzsz — trasferimento in-band

trzsz continua a usare lo stream del terminale, senza porta extra o agent remoto:

- Upload/download attraverso lo stream terminale esistente
- Funziona attraverso catene ProxyJump
- File picker nativi evitano i limiti di memoria del browser
- Trasferimento bidirezionale, supporto directory, limiti configurabili

### Export `.taim` cifrato

- **ChaCha20-Poly1305 AEAD** authenticated encryption
- **Argon2id KDF**: 256 MB memory cost, 4 iterations, aumenta il costo brute-force GPU
- Copre connections, forwards, settings, comandi rapidi, impostazioni plugin e segreti portabili

</details>


---

## Eseguire dal sorgente

**Requisiti:** toolchain Rust (edizione 2024) e un ambiente desktop in grado di eseguire GPUI.

```sh
cargo run
TAIM_RENDER_PROFILE=compatibility cargo run
./scripts/build/build-cli.sh
./scripts/build/build-agent.sh
```

### Architettura

Sul desktop, interfaccia, sessioni di terminale e SSH condividono un processo Rust. L’agente remoto opzionale e i programmi ausiliari della piattaforma vengono eseguiti separatamente. L’emulatore elabora l’output del PTY o del canale SSH e GPUI lo visualizza. La versione per browser riutilizza l’emulatore, la superficie di disegno e l’interfaccia dello spazio di lavoro, ma gestisce le connessioni in modo indipendente.

`NodeRouter` distribuisce connessioni dal pool DashMap `SshConnectionRegistry`. Terminali, SFTP, inoltri ed editor condividono una connessione per server salvo un terminale configurato per usarne una propria. Stati: `connecting → active → idle → link_down → reconnecting`. Se un host di salto fallisce, i server a valle passano a `link_down`. Ogni regola di inoltro ha il proprio listener. Dopo la riconnessione, le sessioni SFTP vengono riacquisite; le operazioni della vecchia connessione non vengono trasferite silenziosamente.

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

Approfondimenti (inglese): [sviluppo](../../docs/development/README.md), [mappa dei crate](../../docs/development/crate-map.md) e [architettura](../../docs/user-guide/en/architecture.md).

---

Con Nix usa `nix build .#taim`, `nix run .` o `nix develop`.

---

## CLI

La CLI senza interfaccia `taim` funziona senza avviare l’app ed è utile per automazione, CI e diagnostica.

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

### Strumento a riga di comando

Installa `taim` da **Impostazioni → Generale → CLI Companion**. Condivide la configurazione dell’app per verifiche, script e backup senza finestra, o per aprire schede da una shell. Le modifiche si pianificano con `--dry-run`, si applicano solo con `--yes` e conservano un backup reversibile.

```bash
taim terminal --cwd ~/project
taim doctor --strict
taim connections search prod
taim forwards list --format json
taim oxide export ./profile.taim --connection prod --password-stdin
```

Completamento per Bash, Zsh, Fish, PowerShell ed Elvish. La [guida CLI (inglese)](../../docs/user-guide/en/cli.md) elenca tutti i comandi.

---

<a id="install"></a>

---

## Tecnologie

| Livello | Tecnologia | Note |
|---|---|---|
| Interfaccia | GPUI (Zed) | Modalità immediata accelerata dalla GPU, interamente in Rust |
| Runtime | Tokio + DashMap | Esecuzione asincrona e mappe concorrenti |
| SSH | russh (`ring`) | Niente OpenSSL/libssh2 nello stack SSH; SSH Agent |
| Terminale | portable-pty + alacritty_terminal | PTY locali, emulazione terminale e grafica Sixel/Kitty |
| Plugin | Wasmtime/WASI e processi | Manifest-only, chiamate host WASM controllate e processi locali che richiedono fiducia esplicita |
| AI e ricerca | SSE + BM25 + HNSW | Streaming dei provider, bigrammi CJK e fusione RRF |
| Editor | tree-sitter (sintassi), buffer personalizzato | Multilingua, supportato da SFTP |
| Crittografia | ChaCha20-Poly1305 + Argon2id | AEAD + KDF ad alta intensità di memoria (256 MB) |
| i18n | oxideterm-i18n | Caricatore integrato, 11 lingue distribuite |

---

## Sicurezza

| Tema | Implementazione |
|---|---|
| Credenziali memorizzate | macOS Keychain / Windows Credential Manager / libsecret |
| Segreti in memoria | I tipi che contengono segreti e i buffer temporanei usano `zeroize` / `Zeroizing` ai confini di proprietà supportati |
| Diagnostica | I report di supporto preferiscono metadati strutturati e indizi oscurati rispetto a payload contenenti segreti |
| Contesto AI | I messaggi inviati ai provider passano attraverso la rimozione dei pattern di credenziali; contesto e azioni del workspace restano sotto il controllo dell’utente |
| `.taim` | ChaCha20-Poly1305 + Argon2id |
| Scritture CLI | dry-run plans, guardie `--yes`, rollback backups |
| Chiavi host | TOFU con `~/.ssh/known_hosts`, rifiuta modifiche inattese |
| Plugins | manifest-only, API host WASM controllata e processi locali che richiedono fiducia esplicita |

## Privacy e sicurezza

- Password e chiavi salvate nel portachiavi di sistema (macOS Keychain, Windows Credential Manager o libsecret su Linux). Le chiavi IA non entrano nei log.
- I segreti in memoria vengono azzerati con zeroize al rilascio.
- Chiavi host accettate al primo uso e confrontate con `~/.ssh/known_hosts`; i cambiamenti vengono rifiutati.
- Il testo per i fornitori IA passa prima attraverso il mascheramento delle credenziali.
- Registrazione disattivata per default, cifrata sul dispositivo, esclusa dal cloud e senza acquisizione di ciò che digiti.
- Notifiche e audit disattivati per default. Attivandoli, i dati restano sul dispositivo con dettagli sensibili cifrati e coprono solo operazioni interne a Taim.
- Pacchetti `.taim` cifrati con ChaCha20-Poly1305 e chiave Argon2id (256 MB di memoria, 4 iterazioni).

---

<a id="build-from-source"></a>

---

## Avviso sull’uso legittimo

Taim è distribuito con licenza GPL-3.0-only senza ulteriori restrizioni di licenza. Durante l’utilizzo, accedere esclusivamente a sistemi, reti e dispositivi di proprietà dell’utente o per i quali si dispone di un’autorizzazione esplicita, nel rispetto delle leggi applicabili. Non utilizzare Taim per accessi non autorizzati, interruzioni di servizi o per aggirare i controlli di accesso.

---

## Contribuire

Sono benvenuti contributi a codice, documentazione, traduzioni, plugin, test e segnalazioni. Discuti le modifiche più ampie o le correzioni ben delimitate in una issue.

```sh
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
```


---

## Supporto e manutenzione

Le segnalazioni di bug e le regressioni riproducibili con diagnostica oscurata hanno priorità. Le richieste di funzionalità vengono valutate in base ad ambito, sicurezza e coerenza con la direzione di Taim come spazio di lavoro per server remoti.

<p align="center">
  <a href="https://github.com/AnalyseDeCircuit/oxideterm/stargazers">
    <img src="https://img.shields.io/github/stars/AnalyseDeCircuit/oxideterm?style=social" alt="GitHub stars">
  </a>
</p>

Se Taim aiuta il tuo workflow, una star GitHub, una riproduzione issue, una correzione di traduzione o un plugin aiutano il progetto a proseguire.


---

## Collegamenti

- [LINUX DO](https://linux.do/)


---

## Licenza

**GPL-3.0-only**. Le informazioni dettagliate sui componenti di terze parti sono in [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md), con ulteriori avvisi in [`NOTICE`](../../NOTICE).

---

## Ringraziamenti

Grazie a `russh`, `GPUI`, `alacritty_terminal`, `portable-pty`, `wasmtime` e `tree-sitter`.
