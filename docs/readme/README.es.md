<h1 align="center">⚡ Taim</h1>

<p align="center">
  <strong>Espacio de trabajo operativo nativo con IA para servidores remotos — aplicación nativa en Rust puro</strong>
  <br>
  Terminales SSH, Mosh, Telnet, serie, RDP/VNC, SFTP, reenvío de puertos y edición ligera en un espacio de trabajo nativo.
  <br>
  Renderizado GPU. Gratis. Sin necesidad de cuenta.
  <br>
  <strong>Sin Electron. Sin WebView integrado. Sin telemetría. Sin suscripción. BYOK primero. SSH puro en Rust sin OpenSSL/libssh2.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-2.0.30-blue" alt="Versión">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="Plataforma">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="Licencia">
  <img src="https://img.shields.io/badge/rust-2024%20edition-orange" alt="Rust 2024">
  <img src="https://img.shields.io/badge/ui-GPUI-green" alt="GPUI">
</p>

<p align="center">
  <sub>Código abierto, local primero y renderizado por GPU con GPUI.</sub>
</p>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.zh-Hans.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.es.md">Español</a> | <a href="README.it.md">Italiano</a> | <a href="README.pt-BR.md">Português</a> | <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <img src="../../docs/media/taim-native-hero.png" alt="Resumen de funciones de Taim" width="920">
</p>

[![Descargas](https://img.shields.io/github/downloads/AnalyseDeCircuit/oxideterm/total)](https://github.com/AnalyseDeCircuit/oxideterm/releases)

[**Descargar**](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest) ·
[**Documentación**](https://oxideterm.app) ·
[**Historial de cambios**](../../.github/release-notes/stable-changelog.md) ·
[**Informar de un problema**](https://github.com/AnalyseDeCircuit/oxideterm/issues) ·
[**Grupo de WeChat**](https://github.com/AnalyseDeCircuit/oxideterm/issues/752) ·
[**Comunidad LINUX DO**](https://linux.do/)

> **Note — Taim is a fork.** This project is distributed by **Lytton** (China) as an independent product named **Taim**. It is derived from the upstream open-source project **OxideTerm** (original author **AnalyseDeCircuit**), licensed under **GPL-3.0-only**. The GPL-3.0 license text continues to govern every copy of this distribution. See [`LEGAL.md`](../../LEGAL.md) for the user-facing legal notice and see [`FORK.md`](../../FORK.md) for the project-level fork manifest covering upstream attribution, downstream redistribution obligations, trademarks, and issue triage. The upstream repository is at <https://github.com/AnalyseDeCircuit/OxideTerm>; Taim source is published at <https://gitee.com/lyttonlee/taim-app>.

---

## Qué es Taim

Taim es un espacio de trabajo de código abierto para SSH y operaciones remotas. Terminales, archivos, reenvío de puertos, herramientas del host y escritorios remotos permanecen en un mismo espacio.

**Qué puedes hacer:**

- Gestionar SSH, Mosh, Telnet, serie, RDP/VNC, SFTP, reenvío de puertos, shells locales y edición ligera en un solo espacio de trabajo
- Mantener el trabajo remoto durante interrupciones breves de red mediante la reconexión Grace Period
- Pedir a Taim Copilot que examine sesiones activas y ejecute acciones aprobadas mediante tu propio proveedor de IA

Tus conexiones y datos operativos siguen bajo tu control. Taim Copilot utiliza tu propio proveedor de IA y no requiere una cuenta.

---

<details>
<summary><b>Memoria comparada con Taim 1.x</b></summary>

Memoria en reposo antes y después del cambio de Tauri (1.x) a GPUI nativo (2.0). Los valores de 1.x incluyen sus procesos WebView.

| Plataforma | 1.x (Tauri) | 2.0 (nativo) | Reducción |
|---|---:|---:|---:|
| macOS | 318.7 MB | 81.3 MB | 74% |
| Windows | 182.4 MB | 23.5 MB | 87% |

![Memoria en reposo de Taim 1.x y 2.0 en los monitores de procesos](../../docs/screenshots/oxideterm-memory-comparison.png)

</details>

---

## ¿Por qué Taim?

| Si te importa… | Taim te ofrece… |
|---|---|
| Un nodo remoto, muchas herramientas | Terminal, SFTP, reenvío de puertos, RDP/VNC, trzsz, IDE nativo, monitorización y Taim Copilot AI permanecen en el mismo espacio de trabajo |
| Una aplicación de escritorio sin Electron ni WebView incluido | GPUI dibuja la interfaz directamente en una superficie GPU, sin distribuir un runtime de navegador |
| Flujos de operación locales primero | SSH, Telnet, SFTP, reenvío, RDP/VNC, shell local, terminales serie y configuración funcionan sin registro |
| Taim Copilot AI con tus propias claves en lugar de créditos de plataforma | Taim Copilot usa tu endpoint de OpenAI, Anthropic, Gemini, Ollama o compatible con OpenAI, con MCP, RAG, controles de razonamiento según el proveedor y acciones del espacio de trabajo aprobadas |
| Estabilidad de reconexión | Grace Period prueba la conexión anterior durante 30 s antes de sustituirla, para que las aplicaciones TUI sobrevivan cortes breves de red |
| SSH en Rust puro y seguridad de credenciales | La pila SSH usa `russh` + `ring` sin OpenSSL/libssh2; las credenciales guardadas usan el llavero del sistema y los paquetes `.taim` usan ChaCha20-Poly1305 + Argon2id |


---

## Capturas de pantalla

Las capturas muestran flujos de terminal, archivos, edición y reenvío en Taim.

Las capturas muestran conexiones, puertos en escucha, archivos y contenido del editor de ejemplo.

### Pantalla de inicio

Vuelve a abrir una conexión guardada, abre un terminal local o importa conexiones desde la pantalla de inicio.

![Pantalla de inicio de Taim con conexiones guardadas y acciones rápidas](../../docs/screenshots/welcome.png)

### Espacio de trabajo mixto

Un terminal SSH, un terminal local, notas Markdown y SFTP en una sola pestaña. Combina páginas de distintos servidores y de tu equipo en hasta 16 paneles.

![Espacio de trabajo de cuatro paneles con SSH, un terminal local, notas y SFTP](../../docs/screenshots/mixed-workspace.png)

### Gestor de sesiones

Organiza las conexiones guardadas en grupos e impórtalas desde la configuración SSH u otros clientes.

![Gestor de sesiones con conexiones de ejemplo agrupadas](../../docs/screenshots/session-manager.png)

### Terminal

Una sesión SSH. La barra lateral muestra las herramientas del servidor: más terminales, SFTP, IDE y reenvío de puertos.

![Terminal SSH con salida en color y acciones de conexión en la barra lateral](../../docs/screenshots/terminal/SSHTERMINAL.png)

### Archivos

Carpetas locales y remotas en paralelo, con la cola de transferencias debajo.

![Gestor SFTP de dos paneles con cola de transferencias](../../docs/screenshots/sftp/sftp.png)

### IDE

Abre un proyecto remoto y edita sus archivos en pestañas.

![Proyecto remoto abierto en el IDE integrado](../../docs/screenshots/miniIDE/miniide.png)

### Reenvío de puertos

Taim enumera los puertos en escucha del servidor. Reenvíalos con un clic o usa un reenvío rápido para herramientas como Jupyter.

![Pantalla de reenvío con opciones rápidas y una lista de puertos en escucha en el servidor](../../docs/screenshots/PORTFORWARD/PORTFORWARD.png)

### Escritorio remoto

Abre un escritorio RDP en una pestaña. Los controles inferiores permiten ajustar el tamaño de la pantalla o volver a conectar.

![Escritorio RDP dentro del espacio de trabajo de Taim](../../docs/screenshots/rdp-desktop.png)

### Gestor de complementos

Gestiona los complementos instalados y explora el catálogo.

![Gestor de complementos con la lista de instalados y filtros por categoría](../../docs/screenshots/plugin-manager.png)

### Sincronización en la nube

Consulta el estado y el historial de la sincronización cifrada en tu propio servidor.

![Resumen de la sincronización con datos de versión y actividad reciente de ejemplo](../../docs/screenshots/cloud-sync.png)

<details>
<summary><b>Mira cómo editar un archivo en un contenedor Docker</b></summary>

![Edición y guardado de un archivo en un contenedor Docker con Taim](../../docs/media/container-file-edit.gif)

</details>


---

## Diseñado para operaciones remotas

Taim mantiene conexiones, archivos, reenvío, herramientas del host, automatización y contexto de IA en un espacio de trabajo Rust. Las herramientas comparten la misma identidad de servidor y el mismo ciclo de sesión.

| Aspecto | Enfoque con navegador integrado | Taim |
|---|---|---|
| **Renderizado** | Motor de navegador y diseño web | GPUI sobre una superficie GPU |
| **Flujo de datos del terminal** | WebSocket → bucle de eventos JS → xterm.js | Entrada Rust → mutación de `TerminalState` → renderizado GPUI |
| **Ciclo de vida de conexión** | Dividido entre frontend y backend | Un único proceso con conexión y reconexión |
| **Contexto de IA** | Copiado mediante un puente de aplicación | Creado desde el espacio de trabajo activo con aprobación del usuario |
| **Runtime de plugins** | Entorno de scripts del navegador | Rutas manifest-only, WASM con capacidades acotadas y procesos que requieren confianza |
| **CLI** | Requiere la aplicación de escritorio en ejecución | Binario independiente con enlace directo a crates |
| **Límite de runtime** | Envoltorio de escritorio más runtime de navegador | Proceso nativo sin runtime de navegador incluido |


---

## Funciones

| Categoría | Funciones |
|---|---|
| **Gestor de sesiones e importaciones** | Busca, ordena, agrupa y anida las conexiones guardadas con etiquetas, colores, iconos y notas; importa desde `~/.ssh/config` (incluidos `Match`, `ProxyJump` y `RemoteCommand`) o desde SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell y XTerminal con vista previa antes de guardar; los hosts importados se mantienen sincronizados con el archivo de configuración, y las conexiones guardadas se pueden exportar de nuevo |
| **Versión portátil y canales de instalación** | Instaladores de Windows para x64/ARM64 y archivos portables `.zip`, DMG y archivos `.app` para macOS, AppImage, `.deb` y `.rpm` para Linux; los recursos de la publicación incluyen firmas y un `sha256sums.txt` de verificación, y las compilaciones de Nix están disponibles con `nix build .#taim` |
| **Barra de comandos y completado** | Barra inferior con entrada multilínea, historial, completado integrado y personalizado, comandos rápidos agrupados y fijables, y plegado de comandos que conserva el código de salida |
| **Terminal y conexiones** | Shells locales, SSH, Mosh, Telnet, serie, paneles divididos, modo de entrada libre, registros de sesión configurables, modo de control nativo tmux -CC con distribución de paneles y separadores arrastrables, grupos de difusión con nombre, envío avanzado a varios destinos, rutas multi-hop y reconexión estable |
| **Archivos y edición remota** | SFTP, colas de transferencia, marcadores, escritura segura, árboles de proyecto y edición en pestañas |
| **Reenvío y redes** | Reenvío local, remoto y SOCKS5 dinámico, reglas guardadas y depuración de sockets |
| **Operaciones del host y escritorio remoto** | Monitorización, procesos, servicios, logs, puertos, tareas, discos, paquetes, contenedores, tmux, RDP y VNC |
| **Taim Copilot y automatización** | Proveedores de IA propios, MCP, RAG local, Agent Skills, acciones aprobadas, sincronización cifrada y CLI |
| **Extensiones y personalización** | Plugins manifest-only, WASM y de proceso, pestañas personalizadas, comandos rápidos, temas, fondos, atajos y 11 idiomas |

---

## Detalle de funcionalidades

Las funciones marcadas como *(plugin)* se instalan desde el mercado de plugins de la aplicación.

### Espacio de trabajo

- Gestor de sesiones: buscar, ordenar, agrupar, importar y exportar conexiones guardadas, con grupos anidados, etiquetas, colores, iconos y notas
- Importación de `~/.ssh/config`, incluidos bloques `Match`, cadenas `ProxyJump` y `RemoteCommand`; los equipos importados se mantienen actualizados
- Importación de SecureCRT, Xshell, Termius, MobaXterm, WindTerm, Electerm, FinalShell y XTerminal (SSH), con vista previa antes de guardar
- Filtros de pestañas: todas, páginas globales, terminales locales o un servidor; las sesiones ocultas siguen ejecutándose
- Hasta 16 paneles por pestaña, combinando terminales, SFTP, IDE, reenvíos, notas, ajustes y escritorios remotos
- Ventanas independientes: mover una pestaña a otra ventana y devolverla sin interrumpir sesiones
- Organizar de 2–16 terminales abiertos en una cuadrícula sin reconectar
- Paleta de comandos para acciones y conexiones guardadas, y modo Zen centrado en una página
- Perfiles de terminal local con intérprete, directorio inicial e icono propios
- Restauración del espacio de trabajo, tamaño de ventana, pantalla completa y ubicación en los monitores

### Terminal

- Detección de intérpretes locales: Unix, Símbolo del sistema, Windows PowerShell, PowerShell Core, Git Bash y Nushell
- Paneles con separadores arrastrables; los nuevos paneles locales heredan el directorio de trabajo
- Búsqueda con expresiones regulares, distinción de mayúsculas y consultas multilínea, independiente por panel
- Integración de Bash, Zsh, Fish, Nushell y PowerShell: directorios, códigos de salida y marcas de comandos; instalación remota desde la aplicación
- Plegado de la salida de comandos terminados, conservando su estado de salida
- Barra de comandos con entrada multilínea, historial, autocompletado de comandos integrado y personalizado, y comandos rápidos
- Sugerencias aproximadas del historial y, opcionalmente, historial persistente por conexión
- Modo de escritura libre para editar el comando actual con el ratón
- Edición de pegados multilínea antes de enviarlos, con deshacer y retirada de delimitadores de bloques de código
- Disparadores por texto o expresiones regulares: enviar entrada, ejecutar un comando rápido, iniciar un programa o crear una acción clicable
- Color semántico para salida sin formato: errores, estados Git, permisos, direcciones y fechas; resaltado por palabras y expresiones regulares
- URL y rutas clicables, marcas de tiempo por línea con milisegundos e indicadores de salida sin leer en las pestañas
- Gráficos Sixel y Kitty, incluidas animaciones Kitty
- Control nativo `tmux -CC` con distribución de paneles y separadores arrastrables
- Grupos de entrada sincronizada y envío de texto o hexadecimal con ritmo, intervalos y repeticiones
- Comandos rápidos con grupos, fijación, parámetros de texto, elección o secretos y reglas de visibilidad por equipo
- Registros de sesión con plantillas de nombres, límites de tamaño y retención, y ANSI opcional; grabaciones `.cast` con reproductor
- Copiar, cortar y pegar sobre selecciones de Vim, Neovim o Emacs, localmente y en sesiones SSH compatibles
- Secuencias de Backspace y Delete y codificación de texto por conexión

### Conexiones

- SSH con contraseña, clave privada, certificados OpenSSH, claves gestionadas, agente SSH, autenticación interactiva por teclado o Kerberos
- Agente SSH detectado o endpoint personalizado (`SSH_AUTH_SOCK` en macOS/Linux, `\\.\pipe\openssh-ssh-agent` en Windows), y reenvío del agente
- Claves Ed25519, RSA y ECDSA; ChaCha20-Poly1305 y AES-GCM; orden de algoritmos ajustable y compatibilidad con servidores antiguos
- Generación y relleno de TOTP ante una solicitud coincidente, en el servidor o cualquier equipo de salto
- Claves FIDO (`ed25519-sk`, `ecdsa-sk`), con solicitudes de PIN y contacto *(plugin)*
- Cadenas de salto con autenticación independiente, proxies HTTP CONNECT y SOCKS5 y ProxyCommand
- Reconexión con periodo de gracia: restaura reenvíos, reanuda transferencias y reabre archivos del editor en la nueva conexión
- Una conexión compartida por servidor o autenticación independiente para cada terminal nuevo
- Reenvío X11 de confianza o no confiable
- Conexiones temporales sin guardar; enlaces `ssh://`, `telnet://`, `mosh://`, `rdp://` y `vnc://` que abren la aplicación
- Mosh con predicción adaptativa del eco local *(plugin)*
- Telnet con negociación, rutas por proxy y finales de línea configurables
- Puertos serie: velocidad, bits de datos, paridad, bits de parada, control de flujo, entrada/salida hexadecimal, Break, DTR y RTS
- Terminales Bluetooth LE mediante Nordic UART Service o características GATT personalizadas

### Archivos y transferencias

- Gestor local/remoto de dos paneles con favoritos, autocompletado de rutas y vistas de lista o árbol
- Marcadores emparejados de rutas locales y remotas por conexión
- Cola paralela con límites de velocidad, tiempo restante, pausa, reanudación y reintento; transferencias SFTP interrumpidas recuperadas en pausa tras reiniciar
- Sobrescribir, omitir o renombrar ante conflictos, para un archivo o todos
- SFTP con alternativa automática SCP si falta el subsistema SFTP
- Conexiones SFTP independientes y transferencias entre servidores a través de la aplicación
- FTP y FTPS explícito
- Soltar archivos en un terminal SSH para subirlos a su directorio actual
- `trz`/`tsz` (trzsz) y `rz`/`sz` (ZMODEM) desde el intérprete remoto; XMODEM, YMODEM y ZMODEM por serie
- Vistas previas de texto, código, Markdown, imágenes, audio, vídeo, hexadecimal y fuentes
- Visores PDF, SQLite, certificados y binarios *(plugin)*
- Ir del terminal al mismo directorio SFTP y enviar un directorio SFTP al terminal

### Editor e IDE

- IDE remoto por SFTP, comandos de shell o agente remoto con índice de símbolos, autocompletado y vigilancia de archivos
- Conversión de terminal inactivo a IDE con el mismo usuario, contenedor y directorio
- Pestañas, árbol con selección múltiple, búsqueda de proyecto y sustituciones con expresiones regulares y grupos de captura
- Archivos de hasta 100 MiB, conservando codificación, BOM y finales de línea
- Guardado seguro con conflictos y guardado automático opcional al cambiar de pestaña
- Recuperación de archivos abiertos y cambios sin guardar tras reiniciar
- Vistas Git de ramas, worktrees, área de preparación, historial, diferencias de commits y estados de fusión o rebase
- Detección y ejecución de tareas del proyecto
- Resaltado de 15 lenguajes integrado y más de 20 adicionales mediante plugins *(plugin)*
- Vista previa Markdown con tablas, fórmulas y notas al pie

### Reenvío de puertos y redes

- Reenvíos locales, remotos y dinámicos SOCKS5 con reglas guardadas que pueden iniciarse con la conexión
- Detección de puertos en escucha y reenvío con un clic
- Túneles SSH independientes sin terminal, opcionalmente al iniciar la aplicación
- Restauración de reenvíos tras reconectar; las reglas detenidas manualmente siguen detenidas
- Proxy global y certificados de confianza del sistema, incluidas CA corporativas, para las peticiones de la aplicación
- Topología de conexiones y depuración puntual de sockets

### Escritorio remoto

- RDP y VNC con teclado, ratón, portapapeles, escala y reconexión *(plugin)*
- RDP multimonitor con perfiles de calidad de red *(plugin)*
- VNC mediante VeNCrypt TLS *(plugin)*
- RDP y VNC a través de equipos de salto SSH *(plugin)*
- Aplicaciones WSLg en un visor integrado (Windows)

### Herramientas del equipo

- Para el equipo local y cualquier servidor SSH
- CPU, memoria, swap, discos, red, carga y latencia con gráficas históricas
- Procesos (señales, pausa, continuación, nice), servicios (systemd, launchd, BSD, Windows), tareas y paquetes; actualizaciones y desinstalaciones winget en Windows
- Registros con preajustes y seguimiento, puertos en escucha con avisos de exposición y sistemas de archivos con alertas de espacio
- Contenedores Docker: estado, puertos, inicio, parada, reinicio y registros
- GPU/NPU: NVIDIA, AMD ROCm, Hygon DCU, Huawei Ascend, Intel XPU, Moore Threads MUSA y Cambricon
- Sesiones tmux, Zellij y Herdr: conectar, crear, dividir y renombrar
- Paneles de grupo y matriz de conexiones; latencia SSH en la barra del terminal

### IA Taim Copilot

- OpenAI (incluida Responses API), Anthropic, Gemini, DeepSeek, xAI Grok, Xiaomi MiMo, Ollama o endpoints compatibles con OpenAI, con ajuste del esfuerzo de razonamiento
- Contexto de los terminales, archivos y ajustes seleccionados; herramientas para ejecutar comandos, manejar programas interactivos, editar y transferir archivos
- Modos de solo lectura, predeterminado o sin aprobación; permisos por categoría, políticas de comandos y revisión adicional de acciones destructivas o con credenciales
- Imágenes adjuntas, ramas de conversación, edición de mensajes y consultas en cola
- Subagentes paralelos, tareas en segundo plano y reanudación tras interrupciones
- Codex y Claude Code mediante ACP; lanzadores OpenCode, Antigravity, Cursor, Grok Build, GitHub Copilot CLI, Qwen Code y Kimi CLI *(plugin)*
- Servidores MCP mediante stdio, Streamable HTTP o SSE heredado
- Control MCP externo para usar conexiones guardadas desde editores y otras herramientas IA, con permisos revocables por grupo
- [Agent Skills](../../docs/agent-skills.md) (`SKILL.md`) con autocompletado `/skill-name`
- Notas Markdown con búsqueda BM25 y vectores HNSW, segmentación CJK y diagramas Mermaid en la vista previa

### Seguridad

- Bloqueo con Touch ID (macOS) o Windows Hello (Windows), sin detener conexiones
- Contraseñas sudo/su guardadas ofrecidas en la solicitud, limitadas al equipo local, una conexión o patrón de equipo; TOTP opcional para solicitudes de dos pasos
- Auditoría con filtros, retención y exportación JSON o CSV
- Grabaciones cifradas con reproducción, búsqueda temporal y velocidad ajustable
- Revisión de permisos antes de activar cada plugin

### Sincronización y copias de seguridad

- WebDAV, almacenamiento compatible S3 (incluido Alibaba Cloud OSS), repositorio Git, GitHub Gist, Dropbox, OneDrive, Google Drive o HTTP JSON
- Selección de datos, fusión de cambios entre dispositivos y resolución individual de conflictos
- Copias de restauración y recuperación de sincronizaciones interrumpidas
- Paquetes `.taim` cifrados para conexiones, reenvíos, ajustes, comandos rápidos y claves; omitir, renombrar, sustituir o fusionar al importar
- Modo portátil desde una carpeta con almacén de claves cifrado propio
- Actualizaciones integradas en los canales estable o beta

### Personalización

- Apariencia clara, oscura o del sistema, temas separados de aplicación y terminal, y editor de temas
- Fondos con imágenes, animaciones o vídeo; efectos de niebla, partículas, meteoros y cáusticas acuáticas, con paquetes adicionales *(plugin)*
- Opacidad y estilo de esquinas de las ventanas
- Pilas de fuentes con CJK, ligaduras y grosores independientes, y tipografía propia del editor
- Escala de interfaz, estilo de cursor, relleno y animaciones
- Atajos personalizados y ajustes con búsqueda y organización modificable
- 11 idiomas, entrada IME y texto bidireccional

### Plugins

| Tipo | Ejecución | Acceso |
|---|---|---|
| **Manifiesto** | Extensión declarativa | Ninguno; no ejecuta código |
| **WASM** | Wasmtime/WASI o proceso auxiliar | Solo capacidades concedidas por el anfitrión |
| **Proceso** | Programa local normal | Acceso de un programa local, sin aislamiento del sistema operativo |

Instala plugins de proceso solo de fuentes fiables. Los de Taim 1.x pueden seguir en la lista, pero 2.x no los ejecuta.

---

<div align="center">

<a href="../../docs/media/ai-terminal-demo.mp4">
  <img src="../../docs/media/ai-terminal-demo.gif" alt="Taim Copilot abre una terminal dentro de Taim" width="920">
</a>

*Taim Copilot sigue una petición del usuario y abre una terminal dentro de Taim.*

</div>

---

## Instalación

[Descargar la última versión](https://github.com/AnalyseDeCircuit/oxideterm/releases/latest)

| Sistema operativo | x64 | ARM64 |
|---|---|---|
| **macOS** | DMG (Intel) | DMG (Apple Silicon) |
| **Windows** | Instalador (`.exe`) · Portable (`.zip`) | Instalador (`.exe`) · Portable (`.zip`) |
| **Linux** | AppImage · `.deb` · `.rpm` | AppImage · `.deb` · `.rpm` |

La página de versiones incluye archivos portátiles, firmas y `sha256sums.txt` para verificar la descarga.

### macOS

Si instalas el DMG manualmente y Gatekeeper bloquea la aplicación, elimina el indicador de cuarentena:

```bash
xattr -cr /Applications/Taim.app
```

### Windows

Si ejecutas el instalador `.exe` manualmente y SmartScreen muestra una advertencia, selecciona **Más información → Ejecutar de todas formas**.

### Linux

```bash
# AppImage
chmod +x Taim_*_linux_*.AppImage && ./Taim_*_linux_*.AppImage

# Debian / Ubuntu
sudo dpkg -i Taim_*_linux_*.deb && sudo apt-get install -f

# Fedora / RHEL-compatible
sudo dnf install ./Taim_*_linux_*.rpm

```

### Si la ventana no se dibuja

Define `TAIM_RENDER_PROFILE=compatibility` en el entorno y reinicia Taim.

### Primeros pasos

1. Abre el **gestor de sesiones** y añade un servidor, o importa equipos desde `~/.ssh/config`.
2. Conéctate para abrir un terminal.
3. Desde el mismo servidor, abre SFTP, reenvíos o el IDE.
4. Para usar Taim Copilot, añade un proveedor IA en **Ajustes**.

---

Para compilar desde el código fuente, consulta la sección « Ejecutar desde el código fuente » más abajo.

---

## Arquitectura

Taim reúne terminal, SSH, Telnet, RDP, VNC, SFTP, reenvío, IDE, IA, plugins y CLI en una arquitectura Rust. Los detalles técnicos aparecen a continuación.

<details>
<summary><strong>Arquitectura, interiores SSH, shell GPUI, reconexión, IA, plugins y más</strong></summary>
<br>

### Arquitectura — núcleo en proceso, sin puente WebView

```text
GPUI Render Loop
  WorkspaceApp / Tab surfaces / GPUI views
        │ en proceso Arc<> / async
Domain Crates
  NodeRouter → SshConnectionRegistry
  TerminalState ← SSH PTY channel
  SftpSession / ForwardingRuntime / IdeWorkspace
  Ai/ACP Entities / CloudSync / Plugin Runtimes
```

No hay frontera de serialización entre la UI y el backend SSH/terminal. Los bytes del terminal modifican `TerminalState` directamente; GPUI lee ese estado y emite draw calls GPU.

### SSH puro en Rust — russh (ring)

- **Sin OpenSSL/libssh2 en la pila SSH** — `ring` proporciona la criptografía SSH
- SSH2 completo: intercambio de claves, canales, subsistema SFTP y reenvío de puertos
- ChaCha20-Poly1305 / AES-GCM, claves Ed25519/RSA/ECDSA
- SSH Agent en Unix (`SSH_AUTH_SOCK`) y Windows (`\\.\pipe\openssh-ssh-agent`)
- ProxyJump multi-hop con autenticación independiente en cada salto

### Reconexión inteligente con Grace Period

1. Detectar timeout de SSH keepalive sin JavaScript timer throttling
2. Tomar instantánea de paneles de terminal, transferencias SFTP, reenvíos y archivos IDE
3. Probar la conexión anterior durante 30 segundos de Grace Period para que las TUI sobrevivan a cambios de red
4. Si no se recupera, reconectar, restaurar reenvíos, reanudar o reintentar transferencias según la estrategia y reabrir archivos IDE

Pipeline: `queued → snapshot → grace-period → ssh-connect → await-terminal → restore-forwards → retry-or-resume-transfers → restore-ide → verify → done`

### Pool de conexiones SSH y ruteo por nodo

- En el modo predeterminado, una conexión SSH física puede servir terminales, SFTP, reenvíos de puertos e IDE; el terminal puede usar una conexión dedicada cuando la política lo requiere
- Cada conexión pasa por `connecting → active → idle → link_down → reconnecting`
- La UI envía comandos por `nodeId`; `NodeRouter` resuelve atómicamente el `connectionId` activo
- `NodeRuntimeStore` mantiene el estado de ejecución de los nodos y exporta instantáneas de topología; los helpers del workspace escriben esas instantáneas en `session_tree.json` y reconstruyen los handles vivos al iniciar
- La caída de un jump host propaga `link_down` a nodos descendientes

### Taim Copilot AI

Taim Copilot sigue siendo BYOK primero, con construcción de contexto dentro del proceso:

- Proveedores: OpenAI, Anthropic, Gemini, Ollama o cualquier punto de acceso OpenAI-compatible
- MCP: transports stdio y SSE, descubrimiento e invocación de herramientas
- RAG: texto completo BM25, índice vectorial HNSW, Reciprocal Rank Fusion, tokenizador CJK bigram
- Los mensajes enviados a proveedores pasan por una redacción de patrones de credenciales; el usuario controla el contexto y las acciones del espacio de trabajo
- Las claves API se guardan en el llavero del sistema y se excluyen expresamente de los registros estructurados y los mensajes del núcleo de escritorio

### Shell desktop GPUI

La UI se dibuja directamente con GPUI, sin pipeline DOM/CSS/JavaScript:

- Tipos de pestaña del espacio de trabajo: terminales locales, SSH, Telnet, serie, RDP, VNC, SFTP, IDE, Forwards, Settings, plugins, Topology y más
- Árbol binario de panes con divisores arrastrables, hasta cuatro panes por pestaña terminal
- Command palette, atajos globales y sidebars hechos con primitives de GPUI
- Immediate-mode rendering reacciona al estado Rust sin round-trip de serialización

### Estado del terminal y renderizado

El renderizado del terminal se modela primero como estado Rust y después GPUI lo dibuja:

- La salida PTY llega a `TerminalState`; scrollback, cursor, selección, marks y estado de búsqueda quedan en Rust
- La política de renderizado puede cambiar entre Boost, Normal e Idle sin esperar cooperación del browser event loop
- Los gráficos Sixel y Kitty se rastrean como assets propios del terminal, no como DOM nodes ni canvas overlays
- Split panes comparten el mismo modelo de estado del espacio de trabajo, por lo que la restauración de pestañas y la reconexión pueden tomar una instantánea juntos la topología del terminal

### Workspace SFTP e IDE

Los archivos remotos forman parte del mismo node espacio de trabajo, no de una función separada:

- Las sesiones SFTP se resuelven por `NodeRouter` y llevan una generación de conexión; reconnect puede adquirir una sesión válida de nuevo, pero una operación de una generación antigua nunca se sustituye silenciosamente por otra conexión
- Las cola de transferenciass rastrean dirección, progreso, retry state y speed limits independientemente de los file panes visibles
- Las pestañas IDE mantienen juntos dirty buffers, remote paths, conflict state y restore metadata
- Cuando el backend lo soporta, las escrituras remotas usan staged/atomic behavior para evitar partial writes en el flujo normal de edición

### Plugins, CLI y diagnósticos

La rama native mantiene extensiones y superficies de soporte dentro de límites Rust-native:

- Los plugins admiten rutas manifest-only, WASM y procesos normales. WASM usa el runtime Wasmtime/WASI integrado; los plugins de proceso son procesos locales sin sandbox del sistema operativo.
- La CLI enlaza directamente crates de dominio para doctor, settings, connections, reenvíos, bundles portables, backups y reports
- Los diagnósticos priorizan conteos, rutas, marcas de función e indicios redactados antes que cargas crudas con secretos
- Los flujos CLI que mutan estado usan dry-run plans, `--yes` guards y rollback backups cuando aplica

### Port reenvío — Lock-Free I/O

- Local `-L`, Remote `-R`, Dynamic SOCKS5 `-D`
- Un único task `ssh_io` posee cada SSH Channel y evita `Arc<Mutex<Channel>>`
- Auto-restore tras reconexión, informe de finalización e tiempo de inactividad

### trzsz — transferencia in-band

trzsz sigue usando el stream del terminal, sin puerto extra ni agent remoto:

- Upload/download por el stream de terminal existente
- Funciona a través de cadenas ProxyJump
- File pickers nativos evitan límites de memoria del navegador
- Transferencia bidireccional, soporte de directorios, límites configurables

### Export `.taim` cifrado

- **ChaCha20-Poly1305 AEAD** authenticated encryption
- **Argon2id KDF**: 256 MB memory cost, 4 iterations, sube el costo de brute force con GPU
- Cubre connections, reenvíos, settings, quick commands, ajustes de plugin y secretos portables

</details>


---

## Ejecutar desde código fuente

**Requisitos:** toolchain de Rust (edición 2024) y un entorno de escritorio capaz de ejecutar GPUI.

```sh
cargo run
TAIM_RENDER_PROFILE=compatibility cargo run
./scripts/build/build-cli.sh
./scripts/build/build-agent.sh
```

### Arquitectura

En el escritorio, la interfaz, las sesiones de terminal y SSH se ejecutan en un mismo proceso de Rust. El agente remoto opcional y las utilidades de la plataforma se ejecutan por separado. El emulador procesa la salida del PTY o de SSH para que GPUI la dibuje. La versión para navegador comparte el emulador, la superficie de dibujo y la interfaz del espacio de trabajo, pero usa sus propios medios de conexión.

`NodeRouter` distribuye conexiones desde `SshConnectionRegistry`, un grupo basado en DashMap. Terminales, SFTP, reenvíos y editor comparten una conexión por servidor salvo que un terminal use una propia. Los estados son `connecting → active → idle → link_down → reconnecting`. Si falla un salto, sus servidores descendientes pasan a `link_down`. Cada regla de reenvío tiene su escucha. Tras reconectar se vuelven a adquirir sesiones SFTP; una operación de la conexión anterior nunca se traslada silenciosamente.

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

Lecturas (inglés): [desarrollo](../../docs/development/README.md), [mapa de crates](../../docs/development/crate-map.md) y [arquitectura](../../docs/user-guide/en/architecture.md).

---

Con Nix, usa `nix build .#taim`, `nix run .` o `nix develop`.

---

## CLI

La CLI sin interfaz `taim` funciona sin iniciar la aplicación y resulta útil para automatización, CI y diagnósticos.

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

### Herramienta de línea de comandos

Instala `taim` desde **Ajustes → General → CLI Companion**. Comparte la configuración de la aplicación para comprobar, automatizar y hacer copias sin ventana, o abrir una pestaña desde cualquier intérprete. Los cambios se previsualizan con `--dry-run`, se aplican solo con `--yes` y guardan una copia reversible.

```bash
taim terminal --cwd ~/project
taim doctor --strict
taim connections search prod
taim forwards list --format json
taim oxide export ./profile.taim --connection prod --password-stdin
```

Autocompletado para Bash, Zsh, Fish, PowerShell y Elvish. La [guía CLI (inglés)](../../docs/user-guide/en/cli.md) enumera todos los comandos.

---

<a id="install"></a>

---

## Tecnologías

| Capa | Tecnología | Notas |
|---|---|---|
| Interfaz | GPUI (Zed) | Modo inmediato acelerado por GPU, íntegramente en Rust |
| Ejecución | Tokio + DashMap | Ejecución asíncrona y mapas concurrentes |
| SSH | russh (`ring`) | Sin OpenSSL/libssh2 en la pila SSH; SSH Agent |
| Terminal | portable-pty + alacritty_terminal | PTY locales, emulación de terminal y gráficos Sixel/Kitty |
| Plugins | Wasmtime/WASI y procesos | Manifest-only, llamadas de host WASM controladas y procesos locales que requieren confianza explícita |
| IA y búsqueda | SSE + BM25 + HNSW | Transmisión de proveedores, bigramas CJK y fusión RRF |
| Editor | tree-sitter (sintaxis), búfer propio | Multilenguaje, respaldado por SFTP |
| Cifrado | ChaCha20-Poly1305 + Argon2id | AEAD + KDF intensiva en memoria (256 MB) |
| i18n | oxideterm-i18n | Cargador integrado, 11 idiomas distribuidos |

---

## Seguridad

| Tema | Implementación |
|---|---|
| Credenciales almacenadas | macOS Keychain / Windows Credential Manager / libsecret |
| Secretos en memoria | Los tipos con secretos y búferes temporales usan `zeroize` / `Zeroizing` en los límites de propiedad compatibles |
| Diagnósticos | Los informes de soporte priorizan metadatos estructurados e indicios redactados frente a cargas con secretos |
| Contexto de IA | Los mensajes enviados a proveedores pasan por una redacción de patrones de credenciales; el usuario controla el contexto y las acciones del espacio de trabajo |
| `.taim` | ChaCha20-Poly1305 + Argon2id |
| Escrituras CLI | dry-run plans, guardas `--yes`, rollback backups |
| Claves de host | TOFU con `~/.ssh/known_hosts`; rechaza cambios inesperados |
| Plugins | manifest-only, API de host WASM controlada y procesos locales que requieren confianza |

## Privacidad y seguridad

- Contraseñas y claves guardadas en el llavero del sistema (macOS Keychain, Windows Credential Manager o libsecret en Linux). Las claves de IA no se incluyen en los registros.
- Los secretos en memoria se borran mediante zeroize al liberarse.
- Las claves del servidor se confían al primer uso y se verifican con `~/.ssh/known_hosts`; se rechazan si cambian.
- El texto enviado a proveedores IA pasa primero por el filtro de credenciales.
- Grabación desactivada por defecto: cifrada en el dispositivo, excluida de la sincronización y sin capturar lo que escribes.
- Notificaciones y auditoría desactivadas por defecto. Al activarlas, los datos quedan en el dispositivo con detalles sensibles cifrados y solo cubren acciones dentro de Taim.
- Paquetes `.taim` cifrados con ChaCha20-Poly1305 y una clave Argon2id (256 MB de memoria, 4 iteraciones).

---

<a id="build-from-source"></a>

---

## Aviso de uso legal

Taim se distribuye bajo GPL-3.0-only sin restricciones de licencia adicionales. Al usarlo, acceda únicamente a sistemas, redes y dispositivos que sean de su propiedad o para los que tenga autorización explícita, y cumpla la legislación aplicable. No utilice Taim para accesos no autorizados, interrupciones de servicios ni para eludir controles de acceso.

---

## Contribuir

Se agradecen contribuciones de código, documentación, traducciones, plugins, pruebas e informes de errores. Comenta los cambios grandes o las correcciones bien delimitadas en un issue.

```sh
cargo run -p oxideterm-cli -- report --bundle ./taim-report.zip
```


---

## Soporte y mantenimiento

Se priorizan los informes de errores y las regresiones reproducibles con diagnósticos redactados. Las solicitudes de funciones se evalúan según su alcance, seguridad y alineación con la dirección de Taim como espacio de trabajo para servidores remotos.

<p align="center">
  <a href="https://github.com/AnalyseDeCircuit/oxideterm/stargazers">
    <img src="https://img.shields.io/github/stars/AnalyseDeCircuit/oxideterm?style=social" alt="GitHub stars">
  </a>
</p>

Si Taim ayuda a tu workflow, una estrella, reproducción de issue, corrección de traducción o plugin hacen más fácil mantener el proyecto.


---

## Enlaces

- [LINUX DO](https://linux.do/)


---

## Licencia

**GPL-3.0-only**. Los avisos detallados de terceros están en [`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md), con información adicional en [`NOTICE`](../../NOTICE).

---

## Agradecimientos

Gracias a `russh`, `GPUI`, `alacritty_terminal`, `portable-pty`, `wasmtime` y `tree-sitter`.
