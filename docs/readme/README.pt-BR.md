<h1 align="center">⚡ Taim</h1>

<p align="center">
  <strong>Espaço de trabalho operacional nativo com IA para servidores remotos — app nativo em Rust puro</strong>
  <br>
  Terminais SSH, Mosh, Telnet, seriais, RDP/VNC, SFTP, encaminhamento de portas e edição leve em um espaço de trabalho nativo.
  <br>
  Renderização GPU. Grátis. Sem necessidade de conta.
  <br>
  <strong>Sem Electron. Sem WebView incorporada. Sem telemetria. Sem assinatura. BYOK primeiro. SSH puro em Rust sem OpenSSL/libssh2.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-2.0.30-blue" alt="Versão">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="Plataforma">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="Licença">
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange" alt="Rust 2024">
  <img src="https://img.shields.io/badge/ui-GPUI-green" alt="GPUI">
</p>

<p align="center">
  <sub>Código aberto, local-first e renderizado por GPU com GPUI.</sub>
</p>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.zh-Hans.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.es.md">Español</a> | <a href="README.it.md">Italiano</a> | <a href="README.pt-BR.md">Português</a> | <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <img src="../../docs/media/taim-native-hero.png" alt="Visão geral dos recursos do Taim" width="920">
</p>

[![Downloads](https://img.shields.io/github/downloads/AnalyseDeCircuit/oxideterm/total)](https://github.com/AnalyseDeCircuit/oxideterm/releases)

[**Baixar**](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest) ·
[**Documentação**](https://oxideterm.app) ·
[**Histórico de alterações**](../../.github/release-notes/stable-changelog.md) ·
[**Relatar um problema**](https://github.com/AnalyseDeCircuit/oxideterm/issues) ·
[**Grupo no WeChat**](https://github.com/AnalyseDeCircuit/oxideterm/issues/752) ·
[**Comunidade LINUX DO**](https://linux.do/)

> **Note — Taim is a fork.** This project is distributed by **Lytton** (China) as an independent product named **Taim**. It is derived from the upstream open-source project **OxideTerm** (original author **AnalyseDeCircuit**), licensed under **GPL-3.0-only**. The GPL-3.0 license text continues to govern every copy of this distribution. See [`LEGAL.md`](../../LEGAL.md) for the user-facing legal notice and see [`FORK.md`](../../FORK.md) for the project-level fork manifest covering upstream attribution, downstream redistribution obligations, trademarks, and issue triage. The upstream repository is at <https://github.com/AnalyseDeCircuit/OxideTerm>; Taim source is published at <https://gitee.com/lyttonlee/taim-app>.

---

## O que é o Taim

Taim é um espaço de trabalho de código aberto para SSH e operações remotas. Terminais, arquivos, encaminhamentos, ferramentas do host e desktops remotos ficam em um só lugar.

**O que você pode fazer:**

- Gerenciar SSH, Mosh, Telnet, serial, RDP/VNC, SFTP, encaminhamento de portas, shells locais e edição leve em um único espaço de trabalho
- Manter o trabalho remoto durante breves interrupções de rede com a reconexão Grace Period
- Pedir ao Taim Copilot que examine sessões ativas e execute ações aprovadas usando seu próprio provedor de IA

Suas conexões e dados operacionais permanecem sob seu controle. Taim Copilot usa seu próprio provedor de IA e não exige conta.

---

<details>
<summary><b>Memória em comparação com Taim 1.x</b></summary>

Memória em repouso antes e depois da migração de Tauri (1.x) para GPUI nativo (2.0). Os valores de 1.x incluem seus processos WebView.

| Plataforma | 1.x (Tauri) | 2.0 (nativo) | Redução |
|---|---:|---:|---:|
| macOS | 318.7 MB | 81.3 MB | 74% |
| Windows | 182.4 MB | 23.5 MB | 87% |

![Memória em repouso do Taim 1.x e 2.0 nos monitores de processos](../../docs/screenshots/oxideterm-memory-comparison.png)

</details>

---

## Por que Taim?

| Se você se importa com… | O Taim oferece… |
|---|---|
| Um nó remoto, muitas ferramentas | Terminal, SFTP, encaminhamento de portas, RDP/VNC, trzsz, IDE nativa, monitoramento e Taim Copilot AI permanecem no mesmo workspace |
| Um app desktop sem Electron ou WebView incluído | A GPUI desenha a interface diretamente em uma superfície de GPU, sem distribuir um runtime de navegador |
| Fluxos operacionais local-first | SSH, Telnet, SFTP, encaminhamento, RDP/VNC, shell local, terminais seriais e configuração funcionam sem cadastro |
| Taim Copilot AI com suas próprias chaves em vez de créditos de plataforma | O Taim Copilot usa seu endpoint OpenAI, Anthropic, Gemini, Ollama ou compatível com OpenAI, com MCP, RAG, controles de raciocínio por provedor e ações aprovadas no workspace |
| Estabilidade de reconexão | Grace Period verifica a conexão anterior por 30 s antes de substituí-la, para que apps TUI sobrevivam a quedas breves de rede |
| SSH em Rust puro e segurança de credenciais | A pilha SSH usa `russh` + `ring` sem OpenSSL/libssh2; as credenciais salvas usam o chaveiro do sistema e os pacotes `.taim` usam ChaCha20-Poly1305 + Argon2id |


---

## Capturas de tela

As capturas mostram os fluxos de terminal, arquivos, edição e encaminhamento do Taim.

As capturas mostram exemplos de conexões, portas em escuta, arquivos e conteúdo do editor.

### Tela inicial

Reabra uma conexão salva, abra um terminal local ou importe conexões pela tela inicial.

![Tela inicial do Taim com conexões salvas e ações rápidas](../../docs/screenshots/welcome.png)

### Espaço de trabalho misto

Um terminal SSH, um terminal local, notas Markdown e SFTP na mesma aba. Combine páginas de diferentes servidores e do seu computador em até 16 painéis.

![Espaço de trabalho com quatro painéis reunindo SSH, um terminal local, notas e SFTP](../../docs/screenshots/mixed-workspace.png)

### Gerenciador de sessões

Organize as conexões salvas em grupos e importe-as da configuração SSH ou de outros clientes.

![Gerenciador de sessões com conexões de demonstração agrupadas](../../docs/screenshots/session-manager.png)

### Terminal

Uma sessão SSH. A barra lateral mostra ferramentas deste servidor: mais terminais, SFTP, IDE e encaminhamento de portas.

![Terminal SSH com saída colorida e ações de conexão na barra lateral](../../docs/screenshots/terminal/SSHTERMINAL.png)

### Arquivos

Pastas locais e remotas lado a lado, com a fila de transferências abaixo.

![Gerenciador SFTP de dois painéis com fila de transferências](../../docs/screenshots/sftp/sftp.png)

### IDE

Abra um projeto remoto e edite seus arquivos em abas.

![Projeto remoto na IDE integrada](../../docs/screenshots/miniIDE/miniide.png)

### Encaminhamento de portas

Taim lista as portas em escuta no servidor. Encaminhe-as com um clique ou use um encaminhamento rápido para ferramentas como Jupyter.

![Tela de encaminhamento com opções rápidas e uma lista de portas em escuta no servidor](../../docs/screenshots/PORTFORWARD/PORTFORWARD.png)

### Área de trabalho remota

Abra uma área de trabalho RDP em uma aba. Os controles abaixo permitem ajustar o tamanho da tela ou reconectar.

![Área de trabalho RDP no espaço de trabalho do Taim](../../docs/screenshots/rdp-desktop.png)

### Gerenciador de plugins

Gerencie os plugins instalados e explore o catálogo.

![Gerenciador com a lista de plugins instalados e filtros por categoria](../../docs/screenshots/plugin-manager.png)

### Sincronização na nuvem

Consulte o estado e o histórico da sincronização criptografada no seu próprio servidor.

![Visão geral da sincronização com dados de versão e atividades recentes de exemplo](../../docs/screenshots/cloud-sync.png)

<details>
<summary><b>Veja como editar um arquivo em um contêiner Docker</b></summary>

![Edição e salvamento de um arquivo em um contêiner Docker no Taim](../../docs/media/container-file-edit.gif)

</details>


---

## Feito para operações remotas

Taim mantém conexões, arquivos, encaminhamentos, ferramentas do host, automação e contexto de IA em um espaço Rust. As ferramentas compartilham a mesma identidade de servidor e o mesmo ciclo de sessão.

| Aspecto | Abordagem com navegador incluído | Taim |
|---|---|---|
| **Renderização** | Motor de navegador e layout web | GPUI em uma superfície de GPU |
| **Fluxo de dados do terminal** | WebSocket → loop de eventos JS → xterm.js | Entrada Rust → mutação de `TerminalState` → renderização GPUI |
| **Ciclo de vida da conexão** | Dividido entre frontend e backend | Um único pipeline no processo para conexão e reconexão |
| **Contexto de IA** | Copiado por uma ponte da aplicação | Criado do workspace ativo com aprovação do usuário |
| **Runtime de plugins** | Ambiente de scripts do navegador | Caminhos manifest-only, WASM com capacidades delimitadas e processos que exigem confiança explícita |
| **CLI** | Exige o app desktop em execução | Binário independente com ligação direta a crates |
| **Limite de runtime** | Wrapper desktop mais runtime de navegador | Processo nativo sem runtime de navegador incluído |


---

## Recursos

| Categoria | Recursos |
|---|---|
| **Gerenciador de sessões e importações** | Pesquise, ordene, agrupe e aninhe conexões salvas com tags, cores, ícones e notas; importe de `~/.ssh/config` (incluindo `Match`, `ProxyJump` e `RemoteCommand`) ou de SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell e XTerminal com pré-visualização antes de salvar; os hosts importados permanecem sincronizados com o arquivo de configuração, e as conexões salvas podem ser exportadas novamente |
| **Versão portátil e canais de instalação** | Instaladores do Windows para x64/ARM64 e arquivos portáteis `.zip`, DMG e arquivos `.app` para macOS, AppImage, `.deb` e `.rpm` para Linux; os recursos da versão incluem assinaturas e um `sha256sums.txt` de verificação, e as compilações Nix ficam disponíveis com `nix build .#taim` |
| **Barra de comandos e conclusão** | Barra inferior com entrada multilinha, histórico, conclusão embutida e personalizada, comandos rápidos agrupados e fixáveis, e recolhimento de comandos que preserva o código de saída |
| **Terminal e conexões** | Shells locais, SSH, Mosh, Telnet, serial, painéis, modo de entrada livre, logs de sessão configuráveis, modo de controle nativo tmux -CC com layout de painéis e divisores arrastáveis, grupos de transmissão nomeados, envio avançado para vários destinos, rotas multi-hop e reconexão estável |
| **Arquivos e edição remota** | SFTP, filas de transferência, favoritos, gravação segura, árvores de projeto e edição em abas |
| **Encaminhamento e rede** | Encaminhamento local, remoto e SOCKS5 dinâmico, regras salvas e depuração de sockets |
| **Operações do host e desktop remoto** | Monitoramento, processos, serviços, logs, portas, tarefas, discos, pacotes, contêineres, tmux, RDP e VNC |
| **Taim Copilot e automação** | Provedores de IA próprios, MCP, RAG local, Agent Skills, ações aprovadas, sincronização criptografada e CLI |
| **Extensões e personalização** | Plugins manifest-only, WASM e de processo, abas personalizadas, comandos rápidos, temas, fundos, atalhos e 11 idiomas |

---

## Detalhes das funcionalidades

Os itens marcados como *(plugin)* são instalados pelo marketplace de plugins dentro do aplicativo.

### Espaço de trabalho

- Gerenciador de sessões com busca, ordenação, grupos, importação/exportação, grupos aninhados, etiquetas, cores, ícones e notas
- Importação de `~/.ssh/config` com blocos `Match`, cadeias `ProxyJump` e `RemoteCommand`; hosts importados mantidos atualizados
- Importação de SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell e XTerminal (SSH), com prévia antes de salvar
- Filtros de abas: todas, páginas globais, terminais locais ou um servidor; sessões ocultas continuam funcionando
- Até 16 painéis por aba, combinando terminais, SFTP, IDE, encaminhamentos, notas, configurações e desktops remotos
- Janelas separadas: mover uma aba para outra janela e trazê-la de volta sem interromper sessões
- Organizar de 2–16 terminais abertos em grade sem reconectar
- Paleta de comandos para ações e conexões salvas e modo Zen focado em uma página
- Perfis de terminal local com shell, diretório inicial e ícone próprios
- Restauração do espaço de trabalho, tamanho da janela, tela cheia e posição nos monitores ao iniciar

### Terminal

- Detecção de shells locais: Unix, Prompt de Comando, Windows PowerShell, PowerShell Core, Git Bash e Nushell
- Painéis com divisórias arrastáveis; novos painéis locais herdam o diretório de trabalho
- Busca com regex, diferenciação de maiúsculas e consultas multilinha, independente por painel
- Integração Bash, Zsh, Fish, Nushell e PowerShell: diretórios, códigos de saída, marcas de comandos e instalação remota pelo aplicativo
- Recolhimento da saída de comandos concluídos, preservando o status de saída
- Barra de comandos com entrada multilinha, histórico, preenchimento automático de comandos integrado e personalizado, e comandos rápidos
- Sugestões aproximadas do histórico e histórico persistente por conexão opcional
- Modo de digitação livre para editar o comando atual com o mouse
- Edição de colagens multilinha antes do envio, com desfazer e remoção dos delimitadores de blocos de código
- Gatilhos de texto ou regex: enviar entrada, executar comando rápido, abrir programa ou tornar o resultado uma ação clicável
- Coloração semântica de saídas sem estilo: erros, estados Git, permissões, endereços e datas; destaque por palavras e regex
- URLs e caminhos clicáveis, horários por linha com milissegundos e marcas de saída não lida nas abas
- Gráficos Sixel e Kitty, incluindo animações Kitty
- Controle nativo `tmux -CC` com disposição de painéis e divisórias arrastáveis
- Grupos de entrada sincronizada e envio de texto ou hexadecimal com ritmo, intervalos e repetições
- Comandos rápidos com grupos, fixação, parâmetros de texto, escolha ou segredos e regras de visibilidade por host
- Logs de sessão com modelos de nomes, limites de tamanho e retenção, ANSI opcional; gravações `.cast` com reprodutor integrado
- Copiar, recortar e colar nas seleções do Vim, Neovim ou Emacs, localmente e em sessões SSH compatíveis
- Sequências de Backspace/Delete e codificação de texto por conexão

### Conexões

- SSH com senha, chave privada, certificado OpenSSH, chaves gerenciadas, agente SSH, autenticação interativa por teclado ou Kerberos
- Agente SSH detectado ou endpoint personalizado (`SSH_AUTH_SOCK` em macOS/Linux, `\\.\pipe\openssh-ssh-agent` no Windows), e encaminhamento de agente
- Chaves Ed25519, RSA e ECDSA, cifras ChaCha20-Poly1305 e AES-GCM, ordem ajustável dos algoritmos e compatibilidade com servidores antigos
- Geração e preenchimento TOTP em solicitações correspondentes, no servidor ou em cada host de salto
- Chaves FIDO (`ed25519-sk`, `ecdsa-sk`) com solicitações de PIN e toque *(plugin)*
- Cadeias de salto com autenticação independente, proxies HTTP CONNECT/SOCKS5 e ProxyCommand
- Reconexão com período de tolerância: restaura encaminhamentos, retoma transferências e reabre arquivos do editor na nova conexão
- Conexão compartilhada por servidor ou autenticação separada para cada terminal novo
- Encaminhamento X11 confiável ou não confiável
- Conexões temporárias sem salvar e links `ssh://`, `telnet://`, `mosh://`, `rdp://` e `vnc://` que abrem o aplicativo
- Mosh com previsão adaptativa do eco local *(plugin)*
- Telnet com negociação de opções, proxy e finais de linha configuráveis
- Serial: velocidade, bits de dados, paridade, bits de parada, controle de fluxo, entrada/saída hexadecimal, Break, DTR e RTS
- Terminais Bluetooth LE via Nordic UART Service ou características GATT personalizadas

### Arquivos e transferências

- Gerenciador local/remoto de dois painéis com favoritos, completamento de caminhos e visualização em lista ou árvore
- Favoritos emparelhados de caminhos locais e remotos por conexão
- Fila paralela com limites de velocidade, tempo restante, pausa, retomada e novas tentativas; SFTP interrompido volta pausado após reiniciar
- Sobrescrever, ignorar ou renomear em conflitos, para um arquivo ou todos
- SFTP com alternativa automática SCP quando não há subsistema SFTP
- Conexões SFTP independentes e transferências entre servidores intermediadas pelo aplicativo
- FTP e FTPS explícito
- Arraste arquivos para um terminal SSH para enviá-los ao diretório atual
- `trz`/`tsz` (trzsz) e `rz`/`sz` (ZMODEM) no shell remoto; XMODEM, YMODEM e ZMODEM em conexões seriais
- Prévias de texto, código, Markdown, imagens, áudio, vídeo, hexadecimal e fontes
- Visualizadores PDF, SQLite, certificados e binários *(plugin)*
- Ir do terminal ao mesmo diretório SFTP e enviar um diretório SFTP ao terminal

### Editor e IDE

- IDE remota por SFTP, comandos shell simples ou agente remoto com índice de símbolos, completamento e monitoramento de arquivos
- Converter terminal ocioso em IDE com o mesmo usuário, contêiner e diretório
- Abas, árvore com seleção múltipla, busca no projeto e substituição com regex e grupos de captura
- Arquivos de até 100 MiB, preservando codificação, BOM e finais de linha
- Salvamento seguro com conflitos e salvamento automático opcional ao trocar de aba
- Restauração de arquivos abertos e alterações não salvas após reiniciar
- Visualizações Git de branches, worktrees, staging, histórico, commits à frente/atrás e estados de merge/rebase
- Detecção e execução de tarefas do projeto
- Destaque de sintaxe para 15 linguagens integrado e mais de 20 adicionais via plugins *(plugin)*
- Prévia Markdown com tabelas, fórmulas e notas de rodapé

### Encaminhamento de portas e rede

- Encaminhamentos locais, remotos e dinâmicos SOCKS5 com regras salvas que podem iniciar com a conexão
- Detecção de portas em escuta e encaminhamento com um clique
- Túneis SSH independentes sem terminal, opcionalmente desde a abertura do aplicativo
- Restauração após reconectar; regras paradas manualmente continuam paradas
- Proxy global e certificados confiáveis do sistema, incluindo CAs empresariais, para solicitações de rede do aplicativo
- Topologia das conexões e depuração pontual de sockets

### Desktop remoto

- RDP e VNC com teclado, mouse, área de transferência, escala e reconexão *(plugin)*
- RDP em vários monitores com perfis de qualidade da rede *(plugin)*
- VNC via VeNCrypt TLS *(plugin)*
- RDP e VNC por hosts de salto SSH *(plugin)*
- Aplicativos WSLg em visualizador integrado (Windows)

### Ferramentas do host

- Para a máquina local e qualquer servidor SSH
- CPU, memória, swap, discos, rede, carga e latência com gráficos de tendências
- Processos (sinais, pausa/continuação, nice), serviços (systemd, launchd, BSD, Windows), tarefas agendadas e pacotes; atualizações e desinstalações winget no Windows
- Logs com predefinições e acompanhamento, portas com indicações de exposição e sistemas de arquivos com alertas de espaço
- Contêineres Docker: status, portas, iniciar, parar, reiniciar e logs
- GPU/NPU para NVIDIA, AMD ROCm, Hygon DCU, Huawei Ascend, Intel XPU, Moore Threads MUSA e Cambricon
- Sessões tmux, Zellij e Herdr: anexar, criar, dividir e renomear
- Painéis do pool e matriz de conexões; latência SSH na barra do terminal

### IA Taim Copilot

- OpenAI (incluindo Responses API), Anthropic, Gemini, DeepSeek, xAI Grok, Xiaomi MiMo, Ollama ou endpoint compatível OpenAI, com controle do esforço de raciocínio
- Contexto dos terminais, arquivos e ajustes selecionados; ferramentas para comandos, programas interativos, edição de arquivos e transferência de dados
- Modos somente leitura, padrão ou sem aprovação; permissões por categoria, políticas de comandos e revisão adicional de ações destrutivas ou com credenciais
- Imagens anexas, ramificações de conversas, edição de mensagens e perguntas seguintes em fila
- Subagentes paralelos, tarefas em segundo plano e retomada após interrupção
- Codex e Claude Code via ACP; inicializadores OpenCode, Antigravity, Cursor, Grok Build, GitHub Copilot CLI, Qwen Code e Kimi CLI *(plugin)*
- Servidores MCP por stdio, Streamable HTTP ou SSE legado
- Controle MCP externo: editores e outras ferramentas IA usam conexões salvas pelo Taim, com permissões revogáveis por grupo
- [Agent Skills](../../docs/agent-skills.md) (`SKILL.md`) com completamento `/skill-name`
- Notas Markdown com busca BM25 e vetorial HNSW, segmentação CJK e diagramas Mermaid nas prévias

### Segurança

- Bloqueio com Touch ID (macOS) ou Windows Hello (Windows), mantendo conexões ativas
- Senhas sudo/su salvas oferecidas na solicitação, limitadas à máquina local, conexão ou padrão de host; TOTP opcional para solicitações de duas etapas
- Auditoria com filtros, retenção e exportação JSON ou CSV
- Gravações cifradas com reprodução, navegação temporal e controle de velocidade
- Revisão de permissões antes de ativar cada plugin

### Sincronização e backup

- WebDAV, armazenamento compatível S3 (incluindo Alibaba Cloud OSS), repositório Git, GitHub Gist, Dropbox, OneDrive, Google Drive ou HTTP JSON
- Escolha dos dados, mesclagem entre dispositivos e resolução individual dos conflitos
- Backups de reversão e recuperação de sincronização interrompida
- Pacotes `.taim` cifrados para conexões, encaminhamentos, ajustes, comandos rápidos e chaves; ignorar, renomear, substituir ou mesclar ao importar
- Modo portátil a partir de pasta com armazenamento de chaves cifrado próprio
- Atualizações integradas pelos canais estável ou beta

### Personalização

- Aparência clara, escura ou do sistema, temas separados para aplicativo e terminal e editor de temas
- Fundos com imagens, animações e vídeos; efeitos de neblina, partículas, meteoros e cáusticas aquáticas, com pacotes extras *(plugin)*
- Opacidade e estilos dos cantos das janelas
- Pilhas de fontes com CJK, ligaduras e pesos separados, além de tipografia própria do editor
- Escala da interface, cursor, espaçamento interno e movimento
- Atalhos personalizados e configurações pesquisáveis e reorganizáveis
- 11 idiomas, entrada IME e texto bidirecional

### Plugins

| Tipo | Execução | Acesso |
|---|---|---|
| **Manifesto** | Extensão declarativa | Nenhum; não executa código |
| **WASM** | Wasmtime/WASI ou processo auxiliar | Apenas capacidades autorizadas pelo host |
| **Processo** | Programa local comum | Acesso de um programa local; sem sandbox do sistema operacional |

Instale plugins de processo apenas de fontes confiáveis. Plugins para Taim 1.x podem aparecer, mas 2.x não os executa.

---

<div align="center">

<a href="../../docs/media/ai-terminal-demo.mp4">
  <img src="../../docs/media/ai-terminal-demo.gif" alt="Taim Copilot abre um terminal dentro do Taim" width="920">
</a>

*Taim Copilot segue um pedido do usuário e abre um terminal dentro do Taim.*

</div>

---

## Instalação

[Baixar a versão mais recente](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest)

| Sistema operacional | x64 | ARM64 |
|---|---|---|
| **macOS** | DMG (Intel) | DMG (Apple Silicon) |
| **Windows** | Instalador (`.exe`) · Portátil (`.zip`) | Instalador (`.exe`) · Portátil (`.zip`) |
| **Linux** | AppImage · `.deb` · `.rpm` | AppImage · `.deb` · `.rpm` |

A página inclui arquivos portáteis, assinaturas e `sha256sums.txt` para verificar o download.

### macOS

Se você instalar o DMG manualmente e o Gatekeeper bloquear o aplicativo, remova o atributo de quarentena:

```bash
xattr -cr /Applications/Taim.app
```

### Windows

Se você executar o instalador `.exe` manualmente e o SmartScreen exibir um aviso, escolha **Mais informações → Executar assim mesmo**.

### Linux

```bash
# AppImage
chmod +x Taim_*_linux_*.AppImage && ./Taim_*_linux_*.AppImage

# Debian / Ubuntu
sudo dpkg -i Taim_*_linux_*.deb && sudo apt-get install -f

# Fedora / RHEL-compatible
sudo dnf install ./Taim_*_linux_*.rpm

```

### Se a janela não for desenhada

Defina `TAIM_RENDER_PROFILE=compatibility` no ambiente e reinicie Taim.

### Primeiros passos

1. Abra o **gerenciador de sessões** e adicione um servidor ou importe hosts de `~/.ssh/config`.
2. Conecte-se para abrir um terminal.
3. No mesmo servidor, abra SFTP, encaminhamentos ou IDE.
4. Para Taim Copilot, adicione um provedor IA em **Configurações**.

---

Para compilar a partir do código-fonte, consulte a seção « Executar a partir do código-fonte » abaixo.

---

## Arquitetura

Taim remove a ponte WebView e mantém terminal, SSH, Telnet, RDP, VNC, SFTP, forwarding, IDE, IA, plugins e CLI em uma arquitetura Rust-native. Os detalhes completos ficam preservados abaixo.

<details>
<summary><strong>Arquitetura, internos SSH, shell GPUI, reconexão, IA, plugins e mais</strong></summary>
<br>

### Arquitetura — núcleo no mesmo processo, sem ponte WebView

```text
GPUI Render Loop
  WorkspaceApp / Tab surfaces / GPUI views
        │ dentro do processo Arc<> / async
Domain Crates
  NodeRouter → SshConnectionRegistry
  TerminalState ← SSH PTY channel
  SftpSession / ForwardingRuntime / IdeWorkspace
  Ai/ACP Entities / CloudSync / Plugin Runtimes
```

Não existe fronteira de serialização entre UI e backend SSH/terminal. Os bytes do terminal modificam `TerminalState` diretamente; GPUI lê o estado e emite draw calls GPU.

### SSH puro em Rust — russh (ring)

- **Sem OpenSSL/libssh2 na pilha SSH** — `ring` fornece a criptografia SSH
- SSH2 completo: troca de chaves, canais, subsistema SFTP, encaminhamento de portas
- ChaCha20-Poly1305 / AES-GCM, chaves Ed25519/RSA/ECDSA
- SSH Agent no Unix (`SSH_AUTH_SOCK`) e Windows (`\\.\pipe\openssh-ssh-agent`)
- ProxyJump multi-hop com autenticação independente em cada salto

### Smart Reconnect com Grace Period

1. Detectar SSH keepalive timeout sem JavaScript timer throttling
2. Fazer instantâneo de painéis de terminal, transferências SFTP, encaminhamentos e arquivos IDE
3. Testar a conexão antiga por 30 segundos de Grace Period para que TUIs sobrevivam a trocas de rede
4. Se a recuperação falhar, reconectar, restaurar encaminhamentos, retomar ou repetir transferências conforme a estratégia e reabrir arquivos IDE

Pipeline: `queued → snapshot → grace-period → ssh-connect → await-terminal → restore-forwards → retry-or-resume-transfers → restore-ide → verify → done`

### Pool de conexões SSH e roteamento por nó

- No modo padrão, uma conexão SSH física pode atender terminais, SFTP, encaminhamentos de portas e IDE; o terminal pode usar uma conexão dedicada quando a política exigir
- Cada conexão passa por `connecting → active → idle → link_down → reconnecting`
- A UI endereça `nodeId`; `NodeRouter` resolve atomicamente o `connectionId` ativo
- `NodeRuntimeStore` mantém o estado de execução dos nós e exporta instantâneos de topologia; helpers do workspace gravam esses instantâneos em `session_tree.json` e reconstroem os handles ativos na inicialização
- Falha em jump host propaga `link_down` para nós downstream

### Taim Copilot AI

Taim Copilot continua BYOK primeiro, com construção de contexto dentro do processo:

- Provedores: OpenAI, Anthropic, Gemini, Ollama ou qualquer ponto de acesso OpenAI-compatible
- MCP: transports stdio e SSE, descoberta e invocação de ferramentas
- RAG: BM25 full-text, índice vetorial HNSW, Reciprocal Rank Fusion, tokenizer CJK bigram
- Mensagens enviadas a provedores passam pela remoção de padrões de credenciais; contexto e ações do espaço de trabalho permanecem sob controle do usuário
- As chaves API ficam no chaveiro do sistema e são excluídas de propósito dos registros estruturados e das mensagens do núcleo desktop

### Shell desktop GPUI

A UI é desenhada diretamente com GPUI, sem pipeline DOM/CSS/JavaScript:

- Tipos de abas do espaço de trabalho: terminais locais, SSH, Telnet, serial, RDP, VNC, SFTP, IDE, Forwards, Settings, plugins, Topology e mais
- Binary pane tree com divisores arrastáveis, até quatro panes por aba terminal
- Command palette, atalhos globais e sidebars feitos com primitives GPUI
- Immediate-mode rendering reage ao estado Rust sem round-trip de serialização

### Estado do terminal e renderização

A renderização do terminal é modelada primeiro como estado Rust e depois desenhada pelo GPUI:

- A saída PTY entra em `TerminalState`; scrollback, cursor, seleção, marks e estado de busca ficam em Rust
- A política de renderização pode alternar entre Boost, Normal e Idle sem esperar cooperação de um browser event loop
- Gráficos Sixel e Kitty são rastreados como assets do terminal, não como DOM nodes ou canvas overlays
- Painéis divididos compartilham o mesmo espaço de trabalho modelo de estado, então restauração de aba e reconnect podem instantâneoar juntos a topologia do terminal

### Workspace SFTP e IDE

Arquivos remotos fazem parte do mesmo node espaço de trabalho, não de uma função separada:

- Sessões SFTP são resolvidas pelo `NodeRouter` com uma geração de conexão; o reconnect pode adquirir uma sessão válida novamente, mas uma operação da geração antiga nunca é substituída silenciosamente por uma conexão nova
- Transfer queues rastreiam direction, progress, retry state e speed limits independentemente dos file panes visíveis
- Abas IDE mantêm juntos dirty buffers, remote paths, conflict state e restore metadata
- Quando o backend suporta, remote writes usam staged/atomic behavior para evitar partial writes no fluxo normal de edição

### Plugins, CLI e diagnósticos

Extensões e superfícies de suporte seguem limites explícitos definidos em Rust:

- Plugins suportam caminhos manifest-only, WASM e processos comuns. WASM usa o runtime Wasmtime/WASI integrado; plugins de processo são processos locais sem sandbox do sistema operacional.
- A CLI linka diretamente crates de domínio para doctor, settings, connections, encaminhamentos, portable bundles, backups e reports
- Diagnósticos priorizam contagens, caminhos, flags de recurso e dicas redigidas em vez de cargas brutas com segredos
- Fluxos CLI que alteram estado usam dry-run plans, `--yes` guards e rollback backups quando aplicável

### Port forwarding — Lock-Free I/O

- Local `-L`, Remote `-R`, Dynamic SOCKS5 `-D`
- Um único task `ssh_io` possui cada SSH Channel e evita `Arc<Mutex<Channel>>`
- Auto-restore após reconnect, relatório de encerramento e tempo limite de inatividade

### trzsz — transferência in-band

trzsz continua usando o stream do terminal, sem porta extra ou agent remoto:

- Upload/download pelo stream terminal existente
- Funciona através de cadeias ProxyJump
- File pickers nativos evitam limites de memória do navegador
- Transferência bidirecional, suporte a diretórios, limites configuráveis

### Export `.taim` criptografado

- **ChaCha20-Poly1305 AEAD** authenticated encryption
- **Argon2id KDF**: 256 MB memory cost, 4 iterations, eleva o custo de brute force por GPU
- Cobre connections, encaminhamentos, settings, quick commands, configurações por plugin e segredos portáteis

</details>


---

## Executar pelo código-fonte

**Requisitos:** toolchain Rust (edição 2024) e um ambiente de desktop capaz de executar GPUI.

```sh
cargo run
TAIM_RENDER_PROFILE=compatibility cargo run
./scripts/build/build-cli.sh
./scripts/build/build-agent.sh
```

### Arquitetura

No desktop, a interface, as sessões de terminal e o SSH são executados no mesmo processo Rust. O agente remoto opcional e os utilitários da plataforma são executados separadamente. O emulador processa a saída do PTY ou do canal SSH para que o GPUI a desenhe. A versão para navegador reutiliza o emulador, a área de desenho e a estrutura visual do espaço de trabalho, com seus próprios meios de conexão.

`NodeRouter` distribui conexões de `SshConnectionRegistry`, um pool baseado em DashMap. Terminais, SFTP, encaminhamentos e editor compartilham uma conexão por servidor, salvo terminal configurado com conexão própria. Estados: `connecting → active → idle → link_down → reconnecting`. Falhas no host de salto levam servidores dependentes a `link_down`. Cada regra de encaminhamento tem listener próprio. Após reconectar, as sessões SFTP são readquiridas; operações da conexão antiga nunca são transferidas silenciosamente.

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

Leituras (inglês): [desenvolvimento](../../docs/development/README.md), [mapa de crates](../../docs/development/crate-map.md) e [arquitetura](../../docs/user-guide/en/architecture.md).

---

Com o Nix, use `nix build .#taim`, `nix run .` ou `nix develop`.

---

## CLI

A CLI sem interface `taim` funciona sem iniciar o app e é útil para automação, CI e diagnósticos.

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

### Ferramenta de linha de comando

Instale `taim` em **Configurações → Geral → CLI Companion**. Compartilha a configuração do aplicativo para verificar, automatizar e fazer backup sem janela, ou abrir abas por qualquer shell. Comandos de alteração mostram o plano com `--dry-run`, só aplicam com `--yes` e mantêm backup para reversão.

```bash
taim terminal --cwd ~/project
taim doctor --strict
taim connections search prod
taim forwards list --format json
taim oxide export ./profile.taim --connection prod --password-stdin
```

Completamento para Bash, Zsh, Fish, PowerShell e Elvish. O [guia CLI (inglês)](../../docs/user-guide/en/cli.md) lista todos os comandos.

---

<a id="install"></a>

---

## Tecnologias

| Camada | Tecnologia | Observações |
|---|---|---|
| Interface | GPUI (Zed) | Modo imediato acelerado por GPU, inteiramente em Rust |
| Execução | Tokio + DashMap | Execução assíncrona e mapas concorrentes |
| SSH | russh (`ring`) | Sem OpenSSL/libssh2 na pilha SSH; SSH Agent |
| Terminal | portable-pty + alacritty_terminal | PTYs locais, emulação de terminal e gráficos Sixel/Kitty |
| Plugins | Wasmtime/WASI e processos | Manifest-only, chamadas de host WASM controladas e processos locais que exigem confiança explícita |
| IA e busca | SSE + BM25 + HNSW | Streaming de provedores, bigramas CJK e fusão RRF |
| Editor | tree-sitter (sintaxe), buffer próprio | Multilíngue, com suporte a SFTP |
| Criptografia | ChaCha20-Poly1305 + Argon2id | AEAD + KDF intensiva em memória (256 MB) |
| i18n | oxideterm-i18n | Carregador integrado, 11 idiomas distribuídos |

---

## Segurança

| Tema | Implementação |
|---|---|
| Credenciais armazenadas | macOS Keychain / Windows Credential Manager / libsecret |
| Segredos na memória | Tipos que contêm segredos e buffers temporários usam `zeroize` / `Zeroizing` nos limites de propriedade compatíveis |
| Diagnósticos | Relatórios de suporte priorizam metadados estruturados e indícios ocultados em vez de dados que contenham segredos |
| Contexto de IA | Mensagens enviadas a provedores passam pela remoção de padrões de credenciais; contexto e ações do espaço de trabalho permanecem sob controle do usuário |
| `.taim` | ChaCha20-Poly1305 + Argon2id |
| Escritas CLI | dry-run plans, proteções `--yes`, rollback backups |
| Chaves de host | TOFU com `~/.ssh/known_hosts`, rejeita alterações inesperadas |
| Plugins | manifest-only, API de host WASM controlada e processos locais que exigem confiança explícita |

## Privacidade e segurança

- Senhas e chaves no chaveiro do sistema (macOS Keychain, Windows Credential Manager ou libsecret no Linux). Chaves IA não são incluídas nos logs.
- Segredos em memória são apagados com zeroize ao serem liberados.
- Chaves de host confiadas no primeiro uso e verificadas com `~/.ssh/known_hosts`; mudanças são rejeitadas.
- Texto enviado a provedores IA passa primeiro pela ocultação de credenciais.
- Gravação desativada por padrão, cifrada no dispositivo, excluída da sincronização e sem capturar o que você digita.
- Notificações e auditoria desativadas por padrão. Quando ativadas, os dados ficam no dispositivo com detalhes sensíveis cifrados e cobrem apenas ações dentro do Taim.
- Pacotes `.taim` cifrados com ChaCha20-Poly1305 e chave derivada por Argon2id (256 MB de memória, 4 iterações).

---

<a id="build-from-source"></a>

---

## Aviso de uso legítimo

O Taim é licenciado sob a GPL-3.0-only, sem restrições adicionais de licença. Ao utilizá-lo, acesse somente sistemas, redes e dispositivos que sejam de sua propriedade ou para os quais você tenha autorização explícita, e cumpra a legislação aplicável. Não use o Taim para acesso não autorizado, interrupção de serviços ou para contornar controles de acesso.

---

## Contribuição

Contribuições de código, documentação, traduções, plugins, testes e relatos de erros são bem-vindas. Discuta mudanças maiores ou correções bem delimitadas em uma issue.

```sh
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
```


---

## Suporte e manutenção

Bugs e regressões reproduzíveis com diagnósticos ocultados são priorizados. Solicitações de recursos são avaliadas por escopo, segurança e alinhamento com a direção do Taim como espaço de trabalho para servidores remotos.

<p align="center">
  <a href="https://github.com/AnalyseDeCircuit/oxideterm/stargazers">
    <img src="https://img.shields.io/github/stars/AnalyseDeCircuit/oxideterm?style=social" alt="GitHub stars">
  </a>
</p>

Se Taim ajuda seu workflow, uma estrela no GitHub, reprodução de issue, correção de tradução ou plugin ajudam o projeto a continuar.


---

## Links

- [LINUX DO](https://linux.do/)


---

## Licença

**GPL-3.0-only**. Os avisos detalhados de terceiros estão em [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md), com informações adicionais em [`NOTICE`](../../NOTICE).

---

## Agradecimentos

Obrigado a `russh`, `GPUI`, `alacritty_terminal`, `portable-pty`, `wasmtime` e `tree-sitter`.
