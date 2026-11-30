<h1 align="center">⚡ Taim</h1>

<p align="center">
  <strong>Espace de travail d’exploitation natif avec IA pour serveurs distants — Application native 100% Rust</strong>
  <br>
  Terminaux SSH, Mosh, Telnet, série, RDP/VNC, SFTP, redirection de ports et édition légère dans un espace de travail natif.
  <br>
  Rendu GPU. Gratuit. Aucun compte requis.
  <br>
  <strong>Sans Electron. Sans WebView embarquée. Sans télémétrie. Sans abonnement. BYOK d'abord. SSH pur Rust sans OpenSSL/libssh2.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-2.0.30-blue" alt="Version">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="Plateforme">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="Licence">
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange" alt="Rust 2024">
  <img src="https://img.shields.io/badge/ui-GPUI-green" alt="GPUI">
</p>

<p align="center">
  <sub>Open source, local-first et rendu par GPU avec GPUI.</sub>
</p>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.zh-Hans.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.es.md">Español</a> | <a href="README.it.md">Italiano</a> | <a href="README.pt-BR.md">Português</a> | <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <img src="../../docs/media/taim-native-hero.png" alt="Aperçu des fonctionnalités d'Taim" width="920">
</p>

[![Téléchargements](https://img.shields.io/github/downloads/AnalyseDeCircuit/oxideterm/total)](https://github.com/AnalyseDeCircuit/oxideterm/releases)

[**Télécharger**](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest) ·
[**Documentation**](https://oxideterm.app) ·
[**Journal des modifications**](../../.github/release-notes/stable-changelog.md) ·
[**Signaler un problème**](https://github.com/AnalyseDeCircuit/oxideterm/issues) ·
[**Groupe WeChat**](https://github.com/AnalyseDeCircuit/oxideterm/issues/752) ·
[**Communauté LINUX DO**](https://linux.do/)

> **Note — Taim is a fork.** This project is distributed by **Lytton** (China) as an independent product named **Taim**. It is derived from the upstream open-source project **OxideTerm** (original author **AnalyseDeCircuit**), licensed under **GPL-3.0-only**. The GPL-3.0 license text continues to govern every copy of this distribution. See [`LEGAL.md`](../../LEGAL.md) for the user-facing legal notice and see [`FORK.md`](../../FORK.md) for the project-level fork manifest covering upstream attribution, downstream redistribution obligations, trademarks, and issue triage. The upstream repository is at <https://github.com/AnalyseDeCircuit/OxideTerm>; Taim source is published at <https://gitee.com/lyttonlee/taim-app>.

---

## Ce qu’est Taim

Taim est un espace de travail open source pour SSH et les opérations distantes. Terminaux, fichiers, redirections, outils hôte et bureaux distants restent réunis dans un même espace.

**Ce que vous pouvez faire :**

- Gérer SSH, Mosh, Telnet, série, RDP/VNC, SFTP, redirections de ports, shells locaux et édition légère dans un seul espace de travail
- Maintenir le travail distant pendant de brèves coupures réseau grâce à la reconnexion Grace Period
- Demander à Taim Copilot d’examiner les sessions actives et d’exécuter des actions approuvées avec votre propre fournisseur d’IA

Vos connexions et données opérationnelles restent sous votre contrôle. Taim Copilot utilise votre propre fournisseur d’IA et aucun compte n’est requis.

---

<details>
<summary><b>Comparaison de la mémoire avec Taim 1.x</b></summary>

Mémoire au repos avant et après le passage de Tauri (1.x) à GPUI natif (2.0). Les chiffres de la version 1.x incluent ses processus WebView.

| Plateforme | 1.x (Tauri) | 2.0 (native) | Réduction |
|---|---:|---:|---:|
| macOS | 318.7 MB | 81.3 MB | 74% |
| Windows | 182.4 MB | 23.5 MB | 87% |

![Mémoire au repos d’Taim 1.x et 2.0 dans les moniteurs de processus](../../docs/screenshots/oxideterm-memory-comparison.png)

</details>

---

## Pourquoi Taim ?

| Si vous recherchez… | Taim vous apporte… |
|---|---|
| Un nœud distant, de nombreux outils | Terminal, SFTP, redirection de ports, RDP/VNC, trzsz, IDE natif, supervision et Taim Copilot AI restent attachés au même espace de travail |
| Une application de bureau sans Electron ni WebView embarquée | GPUI dessine l’interface directement sur une surface GPU, sans livrer de runtime de navigateur |
| Des flux d’exploitation local-first | SSH, Telnet, SFTP, redirection, RDP/VNC, shell local, terminaux série et configuration fonctionnent sans inscription |
| Taim Copilot AI avec vos propres clés plutôt que des crédits de plateforme | Taim Copilot utilise votre point de terminaison OpenAI, Anthropic, Gemini, Ollama ou compatible OpenAI, avec MCP, RAG, contrôles de raisonnement adaptés au fournisseur et actions approuvées |
| La stabilité de reconnexion | Grace Period sonde l’ancienne connexion pendant 30 s avant son remplacement, afin que les applications TUI survivent aux brèves coupures réseau |
| SSH Rust pur et sécurité des identifiants | La pile SSH utilise `russh` + `ring` sans OpenSSL/libssh2 ; les identifiants enregistrés utilisent le trousseau système et les paquets `.taim` utilisent ChaCha20-Poly1305 + Argon2id |


---

## Captures d’écran

Les captures ci-dessous présentent les parcours terminal, fichiers, édition et redirection d’Taim.

Les connexions, les ports en écoute, les fichiers et le contenu de l’éditeur présentés dans les captures sont des exemples.

### Écran d’accueil

Rouvrez une connexion enregistrée, ouvrez un terminal local ou importez des connexions depuis l’écran d’accueil.

![Écran d’accueil d’Taim avec les connexions enregistrées et les actions rapides](../../docs/screenshots/welcome.png)

### Espace de travail mixte

Un terminal SSH, un terminal local, des notes Markdown et SFTP réunis dans un même onglet. Combinez les pages de plusieurs serveurs et de votre machine dans un maximum de 16 volets.

![Espace de travail à quatre volets réunissant SSH, un terminal local, des notes et SFTP](../../docs/screenshots/mixed-workspace.png)

### Gestionnaire de sessions

Organisez les connexions enregistrées en groupes et importez-les depuis la configuration SSH ou d’autres clients.

![Gestionnaire de sessions avec des connexions de démonstration regroupées](../../docs/screenshots/session-manager.png)

### Terminal

Une session SSH. La barre latérale présente les outils disponibles sur ce serveur : terminaux supplémentaires, SFTP, IDE et redirection de ports.

![Terminal SSH avec une sortie en couleur et des actions de connexion dans la barre latérale](../../docs/screenshots/terminal/SSHTERMINAL.png)

### Fichiers

Dossiers locaux et distants côte à côte, avec la file de transfert en dessous.

![Gestionnaire SFTP à deux volets avec file de transfert](../../docs/screenshots/sftp/sftp.png)

### IDE

Ouvrez un projet distant et modifiez ses fichiers dans des onglets.

![Projet distant ouvert dans l’IDE intégré](../../docs/screenshots/miniIDE/miniide.png)

### Redirection de ports

Taim répertorie les ports en écoute sur le serveur. Redirigez-les en un clic ou utilisez une redirection rapide pour des outils comme Jupyter.

![Écran de redirection avec des raccourcis et la liste des ports en écoute sur le serveur](../../docs/screenshots/PORTFORWARD/PORTFORWARD.png)

### Bureau à distance

Ouvrez un bureau RDP dans un onglet. Les commandes en dessous permettent d’ajuster l’affichage ou de se reconnecter.

![Bureau RDP ouvert dans l’espace de travail Taim](../../docs/screenshots/rdp-desktop.png)

### Gestionnaire d’extensions

Gérez les extensions installées et parcourez le catalogue.

![Gestionnaire d’extensions avec la liste des extensions installées et des filtres par catégorie](../../docs/screenshots/plugin-manager.png)

### Synchronisation dans le cloud

Consultez l’état et l’historique de la synchronisation chiffrée sur votre propre serveur.

![Vue d’ensemble de la synchronisation avec des informations de version et un historique de démonstration](../../docs/screenshots/cloud-sync.png)

<details>
<summary><b>Voyez comment modifier un fichier dans un conteneur Docker</b></summary>

![Modification et enregistrement d’un fichier dans un conteneur Docker avec Taim](../../docs/media/container-file-edit.gif)

</details>


---

## Conçu pour les opérations distantes

Taim réunit connexions, fichiers, redirections, outils hôte, automatisation et contexte IA dans un espace Rust. Les outils partagent la même identité serveur et le même cycle de session.

| Aspect | Approche avec navigateur embarqué | Taim |
|---|---|---|
| **Rendu** | Moteur de navigateur et mise en page web | GPUI sur une surface GPU |
| **Flux de données du terminal** | WebSocket → boucle d’événements JS → xterm.js | Entrée Rust → mutation de `TerminalState` → rendu GPUI |
| **Cycle de vie des connexions** | Réparti entre frontend et backend | Un pipeline de connexion et reconnexion dans un seul processus |
| **Contexte IA** | Copié via un pont applicatif | Construit depuis l’espace de travail actif avec accord de l’utilisateur |
| **Runtime des plugins** | Environnement de scripts navigateur | Chemins manifest-only, WASM à capacités limitées et processus nécessitant une confiance explicite |
| **CLI** | Nécessite l’application de bureau en cours d’exécution | Binaire autonome avec liaison directe aux crates |
| **Frontière d’exécution** | Enveloppe de bureau et runtime navigateur | Processus natif sans runtime navigateur embarqué |


---

## Fonctions

| Catégorie | Fonctions |
|---|---|
| **Gestionnaire de sessions et imports** | Recherchez, triez, groupez et imbriquez les connexions enregistrées avec étiquettes, couleurs, icônes et notes ; importez depuis `~/.ssh/config` (y compris `Match`, `ProxyJump` et `RemoteCommand`) ou depuis SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell et XTerminal avec un aperçu avant enregistrement ; les hôtes importés restent synchronisés avec le fichier de configuration, et les connexions enregistrées peuvent être réexportées |
| **Version portable et canaux d’installation** | Installateurs Windows x64/ARM64 et archives portables `.zip`, DMG et archives `.app` pour macOS, AppImage, `.deb` et `.rpm` pour Linux ; les ressources de publication portent des signatures et un `sha256sums.txt` de vérification, et les builds Nix sont disponibles via `nix build .#taim` |
| **Barre de commandes et complétion** | Barre inférieure avec saisie multiligne, historique, complétions intégrées et personnalisées, commandes rapides groupées et épinglables, et repli des commandes qui conserve le code de sortie |
| **Terminal et connexions** | Shells locaux, SSH, Mosh, Telnet, série, volets, mode de saisie libre, journaux de session configurables, mode de contrôle natif tmux -CC avec disposition des volets et séparateurs redimensionnables, groupes de diffusion nommés, envoi avancé vers plusieurs cibles, routes multi-hop et reconnexion stable |
| **Fichiers et édition distante** | SFTP, files de transfert, favoris, écritures sûres, arbres de projet et édition par onglets |
| **Redirection et réseau** | Redirections locale, distante et SOCKS5 dynamique, règles enregistrées et débogage de sockets |
| **Opérations hôte et bureau distant** | Supervision, processus, services, journaux, ports, tâches, disques, paquets, conteneurs, tmux, RDP et VNC |
| **Taim Copilot et automatisation** | Fournisseurs IA personnels, MCP, RAG local, Agent Skills, actions approuvées, synchronisation chiffrée et CLI |
| **Extensions et personnalisation** | Plugins manifest-only, WASM et processus, onglets personnalisés, commandes rapides, thèmes, arrière-plans, raccourcis et 11 langues |

---

## Détail des fonctionnalités

Les éléments marqués *(plugin)* s’installent depuis le catalogue de plugins de l’application.

### Espace de travail

- Gestionnaire de sessions : recherche, tri, groupes, import et export des connexions, groupes imbriqués, étiquettes, couleurs, icônes et notes
- Import de `~/.ssh/config`, avec blocs `Match`, chaînes `ProxyJump` et `RemoteCommand` ; les hôtes importés restent synchronisés
- Import depuis SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell et XTerminal (SSH), avec aperçu avant enregistrement
- Filtrage des onglets : tous, pages globales, terminaux locaux ou un serveur ; les sessions masquées continuent de fonctionner
- Jusqu’à 16 volets par onglet, mêlant terminaux, SFTP, IDE, redirections, notes, paramètres et bureaux distants
- Fenêtres détachées : déplacer un onglet dans une autre fenêtre puis le ramener sans interrompre ses sessions
- Disposition de 2–16 terminaux ouverts en grille, sans reconnexion
- Palette de commandes pour les actions et connexions enregistrées, et mode Zen centré sur une page
- Profils de terminal local avec shell, répertoire initial et icône propres
- Restauration de l’espace de travail, de la taille de fenêtre, du plein écran et du placement sur les écrans au démarrage

### Terminal

- Détection des shells locaux : shells Unix, Invite de commandes, Windows PowerShell, PowerShell Core, Git Bash et Nushell
- Volets divisés avec séparateurs déplaçables ; un nouveau volet local reprend le répertoire courant
- Recherche par expressions régulières, respect de la casse et requêtes multilignes, indépendante dans chaque volet
- Intégration de Bash, Zsh, Fish, Nushell et PowerShell : répertoire courant, codes de sortie et repères de commandes ; installation sur les serveurs depuis l’application
- Repli des commandes terminées avec conservation de leur état de sortie
- Barre de commandes avec saisie multiligne, historique, complétion de commandes intégrée et personnalisée, et commandes rapides
- Suggestions approximatives depuis l’historique, et historique persistant par connexion en option
- Mode de saisie libre pour modifier la commande courante avec la souris
- Modification des collages multilignes avant envoi, avec annulation et retrait des délimiteurs de blocs de code
- Déclencheurs sur texte ou expressions régulières : envoyer une saisie, exécuter une commande rapide, lancer un programme ou rendre le résultat cliquable
- Coloration sémantique des sorties sans style : erreurs, états Git, permissions, adresses et dates ; surlignage par mots-clés et expressions régulières
- URL et chemins cliquables, horodatage par ligne à la milliseconde et marqueurs de sortie non lue sur les onglets
- Graphiques Sixel et Kitty, y compris les animations Kitty
- Mode de contrôle natif `tmux -CC` avec disposition des volets et séparateurs déplaçables
- Groupes de saisie synchronisée et envoi de commandes en texte ou hexadécimal avec cadence, intervalles et répétitions
- Commandes rapides avec groupes, épinglage, paramètres texte, choix ou secrets, et règles d’affichage par hôte
- Journaux de session : modèles de noms, limites de taille et de conservation, codes ANSI facultatifs ; enregistrements `.cast` et lecteur intégré
- Copier, couper et coller dans les sélections de Vim, Neovim ou Emacs, en local et dans les sessions SSH prises en charge
- Séquences Backspace et Delete et encodage du texte configurables par connexion

### Connexions

- Authentification SSH par mot de passe, clé privée, certificat OpenSSH, clé gérée, agent SSH, échange interactif au clavier ou Kerberos
- Agent SSH détecté ou endpoint personnalisé (`SSH_AUTH_SOCK` sur macOS/Linux, `\\.\pipe\openssh-ssh-agent` sur Windows), et transfert d’agent
- Clés Ed25519, RSA et ECDSA, chiffrements ChaCha20-Poly1305 et AES-GCM, ordre des algorithmes réglable et option pour serveurs anciens
- Génération et saisie des codes TOTP à une invite correspondante, sur le serveur ou chaque hôte de rebond
- Clés de sécurité FIDO (`ed25519-sk`, `ecdsa-sk`) avec demande de PIN et de contact *(plugin)*
- Chaînes d’hôtes de rebond avec authentification par saut, proxys HTTP CONNECT et SOCKS5 en amont, et ProxyCommand
- Reconnexion avec délai de grâce, restauration des redirections, reprise des transferts et réouverture des fichiers de l’éditeur sur la nouvelle connexion
- Connexion partagée par serveur ou authentification distincte pour chaque nouveau terminal
- Transfert X11 en mode de confiance ou non
- Connexions temporaires sans enregistrement ; liens `ssh://`, `telnet://`, `mosh://`, `rdp://` et `vnc://` ouverts dans l’application
- Mosh avec prédiction adaptative de l’écho local *(plugin)*
- Telnet : négociation des options, routage par proxy et fins de ligne configurables
- Ports série : débit, bits de données, parité, bits d’arrêt, contrôle de flux, entrées/sorties hexadécimales, Break, DTR et RTS
- Terminaux Bluetooth LE via Nordic UART Service ou caractéristiques GATT personnalisées

### Fichiers et transferts

- Gestionnaire local/distant à deux volets, favoris, complétion de chemins et vues en liste ou arborescence
- Favoris associant chemins locaux et distants, enregistrés par connexion
- File avec transferts parallèles, limites de débit, temps restant, pause, reprise et nouvel essai ; les transferts SFTP interrompus reviennent en pause après redémarrage
- Écraser, ignorer ou renommer en cas de conflit, pour un fichier ou tous
- SFTP avec repli automatique vers SCP si le serveur n’a pas de sous-système SFTP
- Connexions SFTP autonomes et transferts entre serveurs relayés par l’application
- FTP et FTPS explicite
- Déposer des fichiers sur un terminal SSH pour les envoyer dans son répertoire courant
- `trz`/`tsz` (trzsz) et `rz`/`sz` (ZMODEM) dans le shell distant ; XMODEM, YMODEM et ZMODEM sur les connexions série
- Aperçus du texte, code, Markdown, images, audio, vidéo, hexadécimal et polices
- Lecteurs PDF, SQLite, certificats et fichiers binaires *(plugin)*
- Passer du terminal au même répertoire dans SFTP et envoyer un répertoire SFTP au terminal

### Éditeur et IDE

- IDE distant via SFTP, commandes shell simples ou agent distant ajoutant indexation des symboles, complétion et surveillance des fichiers
- Conversion d’un terminal inactif en IDE avec le même utilisateur, conteneur et répertoire
- Onglets, arborescence de projet avec sélection multiple, recherche de projet et remplacement par expressions régulières avec groupes de capture
- Fichiers jusqu’à 100 MiB, avec conservation de l’encodage, du BOM et des fins de ligne
- Enregistrement sûr avec gestion des conflits et sauvegarde automatique facultative au changement d’onglet
- Restauration des fichiers ouverts et modifications non enregistrées après redémarrage
- Vues Git : branches, worktrees, index, historique, compteurs d’avance/retard et états de fusion ou rebase
- Détection et exécution des tâches du projet
- Coloration syntaxique de 15 langages intégrés et de plus de 20 autres via plugins *(plugin)*
- Aperçu Markdown avec tableaux, formules et notes de bas de page

### Redirection de ports et réseau

- Redirections locales, distantes et dynamiques (SOCKS5), règles enregistrées pouvant démarrer avec la connexion
- Détection des ports en écoute sur le serveur et redirection en un clic
- Tunnels SSH autonomes sans terminal, avec démarrage facultatif au lancement de l’application
- Restauration des redirections après reconnexion ; les règles arrêtées manuellement le restent
- Proxy global et certificats approuvés du système, y compris les autorités d’entreprise, pour les requêtes réseau de l’application
- Vue de la topologie des connexions et débogage ponctuel de sockets

### Bureau à distance

- RDP et VNC : clavier, souris, presse-papiers, mise à l’échelle et reconnexion *(plugin)*
- RDP sur plusieurs écrans avec profils de qualité réseau *(plugin)*
- VNC sur VeNCrypt TLS *(plugin)*
- RDP et VNC via des hôtes de rebond SSH *(plugin)*
- Applications WSLg dans un visualiseur intégré (Windows)

### Outils d’administration

- Sur la machine locale et tout serveur SSH
- CPU, mémoire, swap, disques, réseau, charge et latence, avec courbes d’évolution
- Processus (signaux, suspension/reprise, nice), services (systemd, launchd, BSD, Windows), tâches planifiées et paquets, avec mises à niveau et désinstallations winget sur Windows
- Journaux avec préréglages et suivi, ports en écoute avec indications d’exposition et systèmes de fichiers avec alertes de manque d’espace
- Conteneurs Docker : état, ports, démarrage, arrêt, redémarrage et journaux
- Surveillance GPU/NPU : NVIDIA, AMD ROCm, Hygon DCU, Huawei Ascend, Intel XPU, Moore Threads MUSA et Cambricon
- Sessions tmux, Zellij et Herdr : attacher, créer, diviser et renommer
- Tableaux de bord du pool et de la matrice de connexions ; latence SSH dans la barre d’outils du terminal

### IA Taim Copilot

- OpenAI (dont Responses API), Anthropic, Gemini, DeepSeek, xAI Grok, Xiaomi MiMo, Ollama ou endpoint compatible OpenAI, avec réglage de l’effort de raisonnement
- Contexte issu des terminaux, fichiers et paramètres sélectionnés ; outils pour exécuter des commandes, piloter des programmes interactifs, modifier des fichiers et transférer des données
- Modes lecture seule, par défaut ou sans approbation, permissions par catégorie d’outils, règles de commandes et examen renforcé des actions destructrices ou liées aux identifiants
- Images jointes, branches de conversation, modification des messages et questions suivantes mises en attente
- Sous-agents en parallèle, tâches en arrière-plan et reprise des tâches après interruption
- Codex et Claude Code via ACP ; lanceurs OpenCode, Antigravity, Cursor, Grok Build, GitHub Copilot CLI, Qwen Code et Kimi CLI *(plugin)*
- Serveurs MCP via stdio, Streamable HTTP ou SSE historique
- Contrôle MCP externe : éditeurs et autres outils IA utilisent vos connexions via Taim, avec permissions révocables par groupe d’outils
- [Agent Skills](../../docs/agent-skills.md) (`SKILL.md`) avec complétion `/skill-name`
- Base de notes Markdown avec recherche BM25 et vectorielle HNSW, segmentation CJK et diagrammes Mermaid dans les aperçus

### Sécurité

- Verrouillage avec Touch ID (macOS) ou Windows Hello (Windows), sans arrêter les connexions
- Mots de passe sudo/su proposés aux invites, limités à la machine locale, une connexion ou un motif d’hôte ; TOTP facultatif pour les invites à deux étapes
- Audit des opérations : filtres, durée de conservation et export JSON ou CSV
- Sessions enregistrées chiffrées avec lecture, déplacement dans la chronologie et vitesse réglable
- Examen des permissions avant l’activation de chaque plugin

### Synchronisation et sauvegarde

- Synchronisation via WebDAV, stockage compatible S3 (dont Alibaba Cloud OSS), dépôt Git, GitHub Gist, Dropbox, OneDrive, Google Drive ou HTTP JSON
- Choix des données synchronisées, fusion des modifications de plusieurs appareils et résolution de chaque conflit
- Sauvegardes de restauration et récupération après synchronisation interrompue
- Paquets `.taim` chiffrés pour connexions, redirections, paramètres, commandes rapides et clés ; ignorer, renommer, remplacer ou fusionner à l’import
- Mode portable exécuté depuis un dossier, avec son propre magasin de clés chiffré
- Mises à jour dans l’application sur le canal stable ou bêta

### Personnalisation

- Apparence claire, sombre ou système, thèmes distincts pour l’application et le terminal, et éditeur de thèmes
- Fonds en images, animations ou vidéos, effets générés de brouillard, particules, météores et caustiques aquatiques ; packs supplémentaires *(plugin)*
- Opacité et style des coins de fenêtre
- Piles de polices avec polices CJK distinctes, ligatures et graisses ; typographie propre à l’éditeur
- Échelle de l’interface, style du curseur, marges internes et animations
- Raccourcis personnalisables et paramètres consultables par recherche et réorganisables
- 11 langues d’interface, saisie IME et texte bidirectionnel

### Plugins

| Type | Exécution | Accès |
|---|---|---|
| **Manifeste** | Extension déclarative | Aucun ; pas de code exécuté |
| **WASM** | Wasmtime/WASI ou processus auxiliaire | Seulement les capacités accordées par l’hôte |
| **Processus** | Processus local ordinaire | Même accès qu’un programme local ; sans bac à sable du système |

N’installez des plugins de type processus que depuis des sources fiables. Les plugins pour Taim 1.x peuvent encore figurer dans la liste, mais 2.x ne les exécute pas.

---

<div align="center">

<a href="../../docs/media/ai-terminal-demo.mp4">
  <img src="../../docs/media/ai-terminal-demo.gif" alt="Taim Copilot ouvre un terminal dans Taim" width="920">
</a>

*Taim Copilot suit une demande utilisateur et ouvre un terminal dans Taim.*

</div>

---

## Installation

[Télécharger la dernière version](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest)

| Système | x64 | ARM64 |
|---|---|---|
| **macOS** | DMG (Intel) | DMG (Apple Silicon) |
| **Windows** | Installateur (`.exe`) · Portable (`.zip`) | Installateur (`.exe`) · Portable (`.zip`) |
| **Linux** | AppImage · `.deb` · `.rpm` | AppImage · `.deb` · `.rpm` |

La page de version propose aussi des archives portables, signatures et un fichier `sha256sums.txt` pour vérifier le téléchargement.

### macOS

Si vous installez le DMG manuellement et que Gatekeeper bloque l’application, supprimez l’attribut de quarantaine :

```bash
xattr -cr /Applications/Taim.app
```

### Windows

Si vous lancez l’installateur `.exe` manuellement et que SmartScreen affiche un avertissement, choisissez **Informations complémentaires → Exécuter quand même**.

### Linux

```bash
# AppImage
chmod +x Taim_*_linux_*.AppImage && ./Taim_*_linux_*.AppImage

# Debian / Ubuntu
sudo dpkg -i Taim_*_linux_*.deb && sudo apt-get install -f

# Fedora / RHEL-compatible
sudo dnf install ./Taim_*_linux_*.rpm

```

### Si la fenêtre ne s’affiche pas

Définissez `TAIM_RENDER_PROFILE=compatibility` dans l’environnement puis relancez Taim.

### Premiers pas

1. Ouvrez le **gestionnaire de sessions** et ajoutez un serveur, ou importez les hôtes de `~/.ssh/config`.
2. Connectez-vous pour ouvrir un terminal.
3. Depuis le même serveur, ouvrez SFTP, les redirections ou l’IDE.
4. Pour utiliser Taim Copilot, ajoutez un fournisseur IA dans les **paramètres**.

---

Pour compiler depuis les sources, consultez la section « Exécuter depuis les sources » ci-dessous.

---

## Architecture

Taim réunit terminal, SSH, Telnet, RDP, VNC, SFTP, redirection, IDE, IA, plugins et CLI dans une architecture Rust. Les détails techniques suivent ci-dessous.

<details>
<summary><strong>Architecture, internes SSH, shell GPUI, reconnexion, IA, plugins et plus</strong></summary>
<br>

### Architecture — cœur en processus, sans pont WebView

```text
GPUI Render Loop
  WorkspaceApp / Tab surfaces / GPUI views
        │ dans le processus Arc<> / async
Domain Crates
  NodeRouter → SshConnectionRegistry
  TerminalState ← SSH PTY channel
  SftpSession / ForwardingRuntime / IdeWorkspace
  Ai/ACP Entities / CloudSync / Plugin Runtimes
```

Il n'y a pas de frontière de sérialisation entre l'UI et le backend SSH/terminal. Les octets du terminal modifient directement `TerminalState`, puis GPUI lit l'état et émet les draw calls GPU.

### SSH pur Rust — russh (ring)

- **Sans OpenSSL/libssh2 dans la pile SSH** — `ring` fournit la cryptographie SSH
- SSH2 complet : échange de clés, canaux, sous-système SFTP, redirection de ports
- ChaCha20-Poly1305 / AES-GCM, clés Ed25519/RSA/ECDSA
- SSH Agent sur Unix (`SSH_AUTH_SOCK`) et Windows (`\\.\pipe\openssh-ssh-agent`)
- ProxyJump multi-hop avec authentification indépendante à chaque saut

### Reconnexion intelligente avec Grace Period

1. Détecter le timeout SSH keepalive sans JavaScript timer throttling
2. Instantané des panneaux de terminal, transferts SFTP, redirections et fichiers IDE
3. Sonder l’ancienne connexion pendant 30 secondes de Grace Period pour laisser survivre les TUI lors d’un changement réseau
4. Si la récupération échoue, reconnecter, restaurer les redirections, reprendre ou retenter les transferts selon la stratégie et rouvrir les fichiers IDE

Pipeline: `queued → snapshot → grace-period → ssh-connect → await-terminal → restore-forwards → retry-or-resume-transfers → restore-ide → verify → done`

### Pool de connexions SSH et routage par nœud

- En mode par défaut, une connexion SSH physique peut servir les panneaux de terminal, SFTP, redirections de ports et IDE ; un terminal peut utiliser une connexion dédiée si la politique l’exige
- Chaque connexion passe par `connecting → active → idle → link_down → reconnecting`
- L’UI adresse `nodeId`; `NodeRouter` résout atomiquement le `connectionId` actif
- `NodeRuntimeStore` conserve l’état d’exécution des nœuds et exporte les snapshots de topologie ; les helpers du workspace écrivent ces snapshots dans `session_tree.json` et reconstruisent les handles actifs au démarrage
- La panne d’un jump host propage `link_down` aux nœuds descendants

### Taim Copilot AI

Taim Copilot reste BYOK d’abord, avec construction du contexte dans le processus :

- Fournisseurs : OpenAI, Anthropic, Gemini, Ollama ou tout point d’accès OpenAI-compatible
- MCP : transports stdio et SSE, découverte et invocation d’outils
- RAG : BM25 full-text, index vectoriel HNSW, Reciprocal Rank Fusion, tokenizer CJK bigram
- Les messages envoyés aux fournisseurs passent par un filtre de motifs d’identifiants ; le contexte et les actions du workspace restent sous le contrôle de l’utilisateur
- Les clés API sont conservées dans le trousseau système et délibérément exclues des journaux structurés et des messages du cœur de l’application

### Shell desktop GPUI

L’UI est dessinée directement avec GPUI, sans pipeline DOM/CSS/JavaScript :

- Types d’onglets de l’espace de travail : terminaux locaux, SSH, Telnet, série, RDP, VNC, SFTP, IDE, Forwards, Settings, plugins, Topology, etc.
- Arbre binaire de panes avec séparateurs déplaçables, jusqu’à quatre panes par onglet terminal
- Command palette, raccourcis globaux et sidebars construits avec des primitives GPUI
- Immediate-mode rendering réagit à l’état Rust sans round-trip de sérialisation

### État du terminal et rendu

Le rendu terminal est d’abord modélisé comme état Rust, puis dessiné par GPUI :

- La sortie PTY arrive dans `TerminalState` ; scrollback, curseur, sélection, marks et état de recherche restent en Rust
- La rendering policy peut passer entre Boost, Normal et Idle sans attendre un browser event loop
- Les graphiques Sixel et Kitty sont suivis comme assets propres au terminal, pas comme DOM nodes ou canvas overlays
- Les panneaux divisés partagent le même modèle de état de l’espace de travail, ce qui permet à restauration d’onglet et reconnect de prendre un instantané ensemble la topologie terminal

### Workspace SFTP et IDE

Les fichiers distants font partie du même node espace de travail, pas d’une fonction séparée :

- Les sessions SFTP sont résolues via `NodeRouter` avec une génération de connexion ; reconnect peut acquérir une session valide, mais une opération de l’ancienne génération n’est jamais remplacée silencieusement par une nouvelle connexion
- Les transfer queues suivent direction, progression, retry state et speed limits indépendamment des file panes visibles
- Les onglets IDE gardent ensemble dirty buffers, remote paths, conflict state et restore metadata
- Lorsque le backend le permet, les écritures distantes utilisent un staged/atomic behavior pour éviter les partial writes dans le flux d’édition normal

### Plugins, CLI et diagnostics

Les extensions et surfaces de support respectent des limites explicites définies en Rust :

- Les plugins prennent en charge les chemins manifest-only, WASM et processus ordinaires. WASM utilise le runtime Wasmtime/WASI intégré ; les plugins processus sont des processus locaux sans sandbox du système d’exploitation.
- La CLI lie directement les crates de domaine pour doctor, settings, connections, redirections, portable bundles, backups et reports
- Les diagnostics privilégient compteurs, chemins, indicateurs de fonctionnalité et indices expurgés plutôt que des charges utiles brutes porteurs de secrets
- Les flows CLI qui modifient l’état utilisent dry-run plans, `--yes` guards et rollback backups lorsque c’est pertinent

### Redirection de ports — Lock-Free I/O

- Local `-L`, Remote `-R`, Dynamic SOCKS5 `-D`
- Un seul task `ssh_io` possède chaque SSH Channel et évite `Arc<Mutex<Channel>>`
- Auto-restauration après reconnexion, rapport de fin et expiration d’inactivité

### trzsz — transfert in-band

trzsz continue d’utiliser le flux terminal, sans port supplémentaire ni agent distant :

- Upload/download via le flux terminal existant
- Fonctionne à travers les chaînes ProxyJump
- Les sélecteurs de fichiers natifs évitent les limites mémoire du navigateur
- Transfert bidirectionnel, dossiers, limites configurables

### Export `.taim` chiffré

- **ChaCha20-Poly1305 AEAD** authenticated encryption
- **Argon2id KDF** : 256 MB memory cost, 4 iterations, augmente le coût du brute force GPU
- Couvre connections, redirections, settings, quick commands, réglages de plugin et secrets portables

</details>


---

## Lancer depuis le code source

**Prérequis :** une chaîne d’outils Rust (édition 2024) et un environnement de bureau capable d’exécuter GPUI.

```sh
cargo run
TAIM_RENDER_PROFILE=compatibility cargo run
./scripts/build/build-cli.sh
./scripts/build/build-agent.sh
```

### Organisation

Sur ordinateur, l’interface, les sessions de terminal et SSH s’exécutent dans un même processus Rust. L’agent distant facultatif et les utilitaires de la plateforme s’exécutent séparément. L’émulateur traite la sortie du PTY ou du canal SSH, puis GPUI l’affiche. La version pour navigateur réutilise l’émulateur, la surface de rendu et l’interface de l’espace de travail, avec ses propres moyens de connexion.

`NodeRouter` distribue les connexions du pool `SshConnectionRegistry` basé sur DashMap. Terminaux, SFTP, redirections et éditeur partagent ainsi une connexion par serveur, sauf terminal configuré pour une connexion dédiée. Les états sont `connecting → active → idle → link_down → reconnecting`. Une panne de l’hôte de rebond place les serveurs en aval en `link_down`. Chaque règle de redirection a son écouteur. Après reconnexion, les sessions SFTP sont réacquises ; une opération de l’ancienne connexion n’est jamais transférée silencieusement.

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

À lire (anglais) : [guide de développement](../../docs/development/README.md), [carte des crates](../../docs/development/crate-map.md) et [architecture](../../docs/user-guide/en/architecture.md).

---

Avec Nix, utilisez `nix build .#taim`, `nix run .` ou `nix develop`.

---

## CLI

La CLI sans interface `taim` fonctionne sans lancer l’application et sert à l’automatisation, à la CI et aux diagnostics.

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

### Outil en ligne de commande

Installez `taim` depuis **Paramètres → Général → CLI Companion**. Il partage la configuration de l’application pour vérifier, automatiser et sauvegarder sans fenêtre, ou ouvrir un onglet depuis un shell. Les commandes de modification affichent un plan avec `--dry-run`, ne s’appliquent qu’avec `--yes` et conservent une sauvegarde de restauration.

```bash
taim terminal --cwd ~/project
taim doctor --strict
taim connections search prod
taim forwards list --format json
taim oxide export ./profile.taim --connection prod --password-stdin
```

Complétion pour Bash, Zsh, Fish, PowerShell et Elvish. Le [guide CLI (anglais)](../../docs/user-guide/en/cli.md) présente toutes les commandes.

---

<a id="install"></a>

---

## Technologies

| Couche | Technologie | Notes |
|---|---|---|
| Interface | GPUI (Zed) | Mode immédiat accéléré par GPU, entièrement en Rust |
| Exécution | Tokio + DashMap | Exécution asynchrone et tables concurrentes |
| SSH | russh (`ring`) | Sans OpenSSL/libssh2 dans la pile SSH ; SSH Agent |
| Terminal | portable-pty + alacritty_terminal | PTY locaux, émulation de terminal et graphismes Sixel/Kitty |
| Plugins | Wasmtime/WASI et processus | Manifest-only, appels hôte WASM contrôlés et processus locaux nécessitant une confiance explicite |
| IA et recherche | SSE + BM25 + HNSW | Diffusion des fournisseurs, bigrammes CJK et fusion RRF |
| Éditeur | tree-sitter (syntaxe), tampon personnalisé | Multilingue, adossé à SFTP |
| Chiffrement | ChaCha20-Poly1305 + Argon2id | AEAD + KDF gourmande en mémoire (256 Mo) |
| i18n | oxideterm-i18n | Chargeur intégré, 11 langues distribuées |

---

## Sécurité

| Sujet | Implémentation |
|---|---|
| Identifiants enregistrés | macOS Keychain / Windows Credential Manager / libsecret |
| Secrets en mémoire | Les types contenant des secrets et les tampons temporaires utilisent `zeroize` / `Zeroizing` aux frontières de possession compatibles |
| Diagnostics | Les rapports d’assistance privilégient les métadonnées structurées et les indices expurgés aux charges contenant des secrets |
| Contexte IA | Les messages envoyés aux fournisseurs passent par un filtre de motifs d’identifiants ; le contexte et les actions du workspace restent sous le contrôle de l’utilisateur |
| `.taim` | ChaCha20-Poly1305 + Argon2id |
| Écritures CLI | dry-run, garde `--yes`, sauvegardes rollback |
| Clés d’hôte | TOFU avec `~/.ssh/known_hosts`, rejette les changements inattendus |
| Plugins | manifest-only, API hôte WASM contrôlée et processus locaux nécessitant une confiance explicite |

## Confidentialité et sécurité

- Mots de passe et clés enregistrés dans le trousseau système (macOS Keychain, Windows Credential Manager, libsecret sur Linux). Les clés des fournisseurs IA sont exclues des journaux.
- Les secrets en mémoire sont effacés par zeroize à leur libération.
- Clés d’hôte approuvées à la première utilisation puis vérifiées avec `~/.ssh/known_hosts` ; une clé modifiée est refusée.
- Le texte envoyé à un fournisseur IA est d’abord filtré pour masquer les identifiants.
- Enregistrement des sessions désactivé par défaut, chiffré sur votre appareil, exclu de la synchronisation et sans capture des frappes.
- Notifications et audit désactivés par défaut. Une fois activés, les données restent sur votre appareil, les détails sensibles sont chiffrés et seules les opérations internes à Taim sont couvertes.
- Paquets `.taim` chiffrés avec ChaCha20-Poly1305 et une clé dérivée par Argon2id (256 MB, 4 itérations).

---

<a id="build-from-source"></a>

---

## Avis d’utilisation légale

Taim est distribué sous licence GPL-3.0-only sans restriction de licence supplémentaire. Lors de son utilisation, accédez uniquement aux systèmes, réseaux et appareils qui vous appartiennent ou pour lesquels vous disposez d’une autorisation explicite, et respectez la législation applicable. N’utilisez pas Taim pour un accès non autorisé, une interruption de service ou le contournement de contrôles d’accès.

---

## Contribution

Les contributions au code, à la documentation, aux traductions, aux plugins, aux tests et aux rapports de bugs sont bienvenues. Discutez les changements importants ou les corrections bien délimitées dans une issue.

```sh
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
```


---

## Support et maintenance

Les bugs et régressions reproductibles avec diagnostics expurgés sont prioritaires. Les demandes de fonctionnalités sont évaluées selon leur périmètre, leur sûreté et leur alignement avec la direction d’Taim pour le espace de travail de serveurs distants.

<p align="center">
  <a href="https://github.com/AnalyseDeCircuit/oxideterm/stargazers">
    <img src="https://img.shields.io/github/stars/AnalyseDeCircuit/oxideterm?style=social" alt="GitHub stars">
  </a>
</p>

Si Taim aide votre workflow, une étoile GitHub, une reproduction, une correction de traduction ou un plugin rendent le projet plus facile à maintenir.


---

## Liens

- [LINUX DO](https://linux.do/)


---

## Licence

**GPL-3.0-only**. Les avis détaillés sur les composants tiers figurent dans [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md), avec des informations complémentaires dans [`NOTICE`](../../NOTICE).

---

## Remerciements

Merci à `russh`, `GPUI`, `alacritty_terminal`, `portable-pty`, `wasmtime` et `tree-sitter`.
