# Glosario (lenguaje del dominio)

Vocabulario propio de capy. Cada término tiene un único significado; el código usa el identificador de la columna «Código». Los detalles viven en el documento enlazado.

## Espacio de trabajo

| Término | Código | Definición |
| --- | --- | --- |
| Espacio | `space` (`newSpace`, `app/src/layout/workspace.js`) | Una carpeta raíz con sus pestañas y un `host` SSH opcional (`null` en local). El explorador, la búsqueda, git y las terminales nuevas usan la carpeta y el host del espacio activo. Un espacio nunca queda vacío: si pierde su última pestaña recibe una terminal nueva. Ver [domain-model.md §1](domain-model.md#1-espacio-de-trabajo). |
| Espacio archivado | `space.archived`, `archiveSpace`, `selectSpace` | Espacio oculto de la barra lateral sin cerrarlo: sus terminales siguen vivas, el ciclo `Ctrl+PgUp/PgDn` lo salta y seleccionarlo lo desarchiva. Ver [domain-model.md §1](domain-model.md#1-espacio-de-trabajo). |
| Espacio remoto | `space.host`, `RemotePool`, `DaemonPool` | Espacio conectado por `ssh` (`ControlMaster`) a un `capyd` remoto (`--stdio` + `--workspace-stdio`), con auto-bootstrap y `capy --askpass` nativo ([architecture.md D30](architecture.md#5-decisiones-d1dn)). |
| Suscripción remota | `FsWatch`, `FileWatch`, `GitWatch`, `RpcClient` | Último valor de cada watch del worker remoto, que el cliente reenvía al reconectar para que el explorador, el editor y git no dejen de refrescarse ([architecture.md D31](architecture.md#5-decisiones-d1dn)). |
| Seguir a la terminal | `space.ui.gitFollow`, `shownRepo`, `repoForDir` (`app/src/git/model.js`), `explorerRoot` (`app/src/explorer/tree.js`) | Interruptor compartido por Cambios y Archivos: Cambios muestra el repositorio de la carpeta viva de la última terminal enfocada (sin agregarlo a `space.gitRepos`) y Archivos usa esa carpeta como raíz ([domain-model.md §4](domain-model.md#4-git)). |
| Repositorios del espacio | `space.gitRepos`, `space.activeGitRepo`, `git_discover`, `git_worktrees` | Sub-repositorios y worktrees vinculados agregados a un espacio para operarlos desde el selector agrupado del panel Git ([domain-model.md §4](domain-model.md#4-git)). |
| Comparación de referencias | `compare_files`, `compare_diff`, `CompareView`, `threeDot` | Diferencia entre dos ramas, tags o commits: merge-base (`base...head`, como un PR) o directa (`base..head`). Desde el historial, la base es siempre el commit más viejo de los dos elegidos ([domain-model.md §4](domain-model.md#4-git)). |
| Vista previa de PR | `gh_pr_fetch`, `ensure_pr_commits` | Archivos y diffs de un pull request sin checkout: trae con `git fetch` los commits base y head que falten (sin refs) y compara con `git_compare_*` como en Comparar ([architecture.md D39](architecture.md#5-decisiones-d1dn)). |
| Información de PR | `gh_pr_info`, `PrInfo`, `checkSummary` | Autor, revisión, estado de merge, primer y último commit y checks de CI de un PR, que Comparar muestra sobre el resumen ([domain-model.md §4](domain-model.md#4-git)). |
| Resumen de comparación | `compareOverview`, `CompareSummary.log` | Lo que muestra la pestaña Comparar: archivos, líneas, commits, cambios por tipo, carpetas con más cambios, autores y los últimos 100 commits de `base..head` (`MAX_COMPARE_LOG`). |
| Árbol de cambios | `ChangeTree` | Lista de archivos cambiados del lateral de la vista multi-archivo agrupada en carpetas compactas con íconos del explorador, +/- y estado. |
| Mapa de cambios | `overviewMarks`, `.ruler` en `DiffPanel` | Franja a la derecha del diff con las líneas quitadas (rojo) y agregadas (verde) a escala del archivo y la zona visible; clic salta a esa altura. |
| Vista multi-diff | `MultiDiffPanel`, `kind: "diff"` + `multi: true`, `DIFF_BATCH_SIZE` | Panel con todos los archivos de una comparación o PR en scroll continuo, árbol de archivos con carpetas compactas y carga por lotes de 6; solo las tarjetas cerca de la vista mantienen un editor montado. |
| Búsqueda del explorador | `formatSearchHits`, `index_search` | Barra `Buscar archivo…` del explorador que filtra por nombre sobre el índice difuso del espacio con el mismo filtro de visibilidad que el árbol. |
| Selector de carpetas | `FolderPicker`, `FolderTree` | Modal propio de capy para elegir la carpeta de un espacio, local o SSH: árbol del explorador solo con carpetas sobre `fs_list`, sin `fs_watch` para no pisar las carpetas vigiladas del explorador. |
| Operación de espacio | `workspace_ops!`, `Call`, `Reply`, `Workspace`, `LocalWorkspace` | Acción de la UI sobre los archivos, git, notas o el sistema de un espacio, declarada una vez y ejecutada en este equipo o en el host SSH con el mismo código ([architecture.md D32](architecture.md#5-decisiones-d1dn)). |
| Watch de plugin | `capy.watch`, `PollSpec`, `Poller`, `plugin-poll` | Suscripción a datos periódicos que muestrea la máquina del espacio y empuja solo cuando cambian; `wake` la adelanta con un comando de eventos ([plugins.md §3](plugins.md#3-api-capy), [architecture.md D33](architecture.md#5-decisiones-d1dn)). |
| Origen de un plugin | `runsOn`, `pluginSource` | Máquina de la que una sección del sidebar lee sus datos: la del espacio activo (`space`) o siempre este equipo (`local`) ([plugins.md §2](plugins.md#2-manifiesto-pluginjson)). |
| Pestaña | `tab` | Un árbol de splits dentro de un espacio, con su panel enfocado, zoom y paneles flotantes. Su orden en `space.tabs` es el de la barra y se cambia arrastrando (`moveTab`). Una pestaña sin paneles desaparece. |
| Árbol de splits | `tree` (`app/src/layout/model.js`) | `split { dir: row | column, ratio, a, b }` o `panel`. Las funciones son puras: devuelven un árbol nuevo. |
| Panel | `panel { id, kind, state }` | La unidad del layout. Terminales, editores, diffs, visores, notas y ajustes son paneles iguales que se mezclan. Mover un panel conserva su `id` y su `state`. |
| Tipo de panel | `kind` | `terminal`, `editor`, `diff`, `settings`, `browser`, `question` (D68), `board` (D69), o un visor (`image`, `pdf`, `csv`, `markdown`, `note`) elegido por `viewerFor()` según la extensión. Los visores `html` y `json` solo se abren con «Vista previa» (`previewFor()`). |
| Vista previa (de un archivo) | `previewFor()` (`app/src/viewers/kinds.js`) | Visor que abre «Vista previa» desde el editor: el visor por defecto de la extensión o uno solo de vista previa (`html`, `json`) para archivos que se editan seguido ([domain-model.md §1](domain-model.md#1-espacio-de-trabajo)). |
| Vista previa de HTML | `HtmlViewer`, `previewDocument`, `PREVIEW_CSP` (`app/src/viewers/html.js`) | El marcado de un `.html` mostrado en un `iframe` aislado, sin scripts ni red ([architecture.md D46](architecture.md#5-decisiones-d1dn), [security.md §3](security.md#3-contenido-no-confiable)). |
| Ancla de lectura | `state.view` de un visor, `captureAnchor`/`resolveAnchor` (`app/src/viewers/scrollAnchor.js`) | Posición guardada de un visor Markdown: título visible + desplazamiento, con `top`/`ratio` de respaldo, para volver al mismo lugar cuando el panel se vuelve a montar ([domain-model.md §1](domain-model.md#1-espacio-de-trabajo)). |
| Vista expandida (Markdown) | `markdownExpand.js` (`frameTables`, `expandTargetOf`, `shouldExpandOnClick`) | Tabla o diagrama Mermaid del visor Markdown abierto a ventana completa con un clic o con ⛶; la tabla es un clon del DOM ya saneado. |
| Visor JSON | `JsonViewer`, `flatten`, `prefersJsonViewer` (`app/src/viewers/json.js`) | Árbol plegable de un JSON, con tope de filas; un `.json` grande o minificado se abre directo en él salvo `asText`. |
| Auto-tiling | `autoDir()` | Un panel nuevo parte al enfocado por su lado más largo (`w >= h` → al lado; si no, abajo). |
| Panel flotante | `floating` (`FLOAT_BOX`) | Panel sacado del layout y dibujado encima, con posición guardada en la pestaña. Si no quedan paneles fijos, los flotantes vuelven al layout. |
| Modo Editor / Normal | `Ctrl+Shift+M` | Editor: explorador fijo. Normal: explorador ocultable. |

## Terminales y agentes

| Término | Código | Definición |
| --- | --- | --- |
| Daemon | `capyd` (`crates/capyd`) | Proceso que es dueño de las PTY y del estado de cada terminal. Sobrevive a la UI. Ver [daemon.md](daemon.md). |
| Sesión | `SessionId`, `SessionInfo` (`capy-proto`) | Una terminal viva dentro de `capyd`. Un panel `terminal` guarda su `sessionId` para volver a engancharse. |
| Cliente activo | `Viewers::active` (`capyd/src/session.rs`) | El cliente que manda el tamaño de una sesión con varios clientes: el último que escribió, hizo `Spawn` o `Attach` ([daemon.md §4.1](daemon.md#41-varios-clientes-en-una-sesión), D40). |
| capy-web | `crates/capy-web`, `app/src/lib/web-transport.js` | Servidor que muestra la UI de capy en un navegador desde la máquina donde corren las terminales (D43, `.docs/web.md`). |
| Feature (del transporte) | `features` del `hello`, `hasFeature()` en `app/src/lib/platform.js` | Capacidad que ofrece el transporte actual (`ssh`, `notes`, `updates`, `window`, `desktopApps`, `desktopNotifications`, `agentPanels`, `plugins`). El escritorio las tiene todas; la UI oculta lo que falta. `capy-web` también manda `pluginBase`, la ruta de los archivos de plugins. |
| Comando compartido | `host_commands!`, `capy_host::cmd`, `REGISTRY` (`crates/capy-host`) | Comando de la UI declarado una vez que sirven el escritorio y `capy-web` (D42). Los que solo tienen sentido en el escritorio están en `DESKTOP_ONLY`. |
| Layout en el host | `SpaceStore` (`capy-core/src/space_state.rs`), `space_state_*`, `app/src/layout/space-sync.js` | Copia del layout de un Space guardada en su máquina (el host SSH, o esta máquina para los locales, D45) con revisión, para retomarlo desde otro equipo (D41). |
| Recuperados | `mergeSpace` (`app/src/layout/workspace.js`) | Pestaña que agrega el merge con los paneles de este cliente que no entraron en la estructura del host. |
| Marca de borrado | `StoredSpace.deleted` (`capy-core/src/space_state.rs`), `pendingDeletes` (`App.svelte`) | Lo que deja en su máquina cerrar un Space (SSH o local): el archivo queda con revisión mayor y sin layout, para que los otros equipos lo cierren en vez de recrearlo (D41). |
| Frame | `take_frame` (`capy-term`), `DaemonMsg::Frame` | Bytes binarios con las filas modificadas de una terminal. La UI los reenvía al WebView sin decodificarlos. |
| Enlace de terminal | bloque de links del frame, `app/src/terminal/links.js` | Rango de celdas de una fila que apunta a una URI: un hyperlink OSC 8 enviado en el frame o una URL `http(s)` detectada en el texto. `Ctrl`+clic lo abre con `open_url` (web) o en el editor (`file://`). |
| Versión de protocolo | `PROTOCOL_VERSION` | Número que la UI y el daemon comparan en el saludo. Si difiere, la UI no habla con ese daemon. |
| Agente | `AgentSpec`, `DEFAULT_AGENTS`, `CATALOG` (`assets/agents/*.json`) | CLI de IA reconocido en el proceso en primer plano de una terminal (`claude`, `codex`, `agy`, `opencode`, más los de `agents.json`). |
| Regla de estado | `Rule`, `RuleSet`, `Reading`, `RuleState` (`capy-agents`, `capyd/src/agents.rs`) | Regla de pantalla del catálogo que decide el estado de un agente por prioridad, región y condición; si ninguna coincide, deciden la actividad, la campana y los `prompts` ([domain-model.md §3](domain-model.md#3-estado-de-un-agente)). |
| Catálogo de agentes | `assets/agents/*.json`, `CATALOG`, `DEFAULT_AGENTS`, `capy_agents::catalog` | Conjunto compartido de Claude Code, Codex, Antigravity y OpenCode con sus nombres, iconos, `prompts`, reanudación y reglas de estado (`rules` y `rulesVersion`); `agents.json` lo amplía sin cambiar las reglas de los incluidos, y la UI manda las reglas al daemon en `AgentSpec`. |
| Lanzar un agente | `launchMenu`, `launchCommand`, `ui.agentsUsed`, `MAX_USED_AGENTS` (`app/src/agents/launch.js`) | Abrir una pestaña desde el menú «+» con un agente instalado en esa máquina; su comando se escribe en la shell de login ([domain-model.md §3](domain-model.md#3-estado-de-un-agente)). |
| Estado del agente | `AgentState` | `Idle`, `Working`, `Waiting`, `Done`. Ver la máquina de estados en [domain-model.md §3](domain-model.md#3-estado-de-un-agente). |
| Sesión en curso sin panel | `detachedSessions`, `detachedAgents`, `closeAllSummary`, `stillDetached` (`app/src/terminal/sessions.js`) | Terminal viva en `capyd` sin panel en el layout de este cliente; se abre desde la paleta o la lista de agentes, o se cierran todas tras una confirmación roja ([web.md §1](web.md#1-piezas)). |
| capy-web a pedido | `webserve::WebServer`, `web_serve_*` (`app/src-tauri/src/webserve.rs`), `WebServeModal` | `capy-web` lanzado desde el escritorio (globo de la barra o paleta), que lo detiene al pedirlo o al cerrarse; **Abrir** usa un código de un solo uso (`#otk=`) que se pasa por stdin ([web.md](web.md)). |
| Acceso remoto (de capy-web) | `web.access`, `accessOptions` (`app/src/lib/web-access.js`), `WebServeModal` | Cómo se abre desde otro equipo el `capy-web` lanzado por el escritorio: Local (túnel SSH), Tailscale (HTTPS o IP) o Cloudflare (dominio propio o túnel rápido) (D47, [web.md §5](web.md#5-acceso-remoto-desde-el-escritorio)). |
| Origen fijado (de capy-web) | `--origin`, `WebState::pin_origin`, `auth::origin_pinned`, `auth::host_pinned` (`crates/capy-web`), `webserve::pin_origin`, `WebServe.origin` | Único origen (`scheme://host[:puerto]`) que sirve `capy-web`; cualquier otro `Host` u `Origin` se rechaza ([security.md §8](security.md#8-interfaz-web-capy-web-d43)). |
| Túnel (de capy-web) | `webtunnel::WebTunnel`, `web_tunnel_*` (`app/src-tauri/src/webtunnel.rs`), `capy_core::tunnel` | Proceso hijo (`tailscale serve` o `cloudflared tunnel …`) que expone el `capy-web` de `127.0.0.1` y muere con él. No es el `ssh -L` que abre el usuario a mano ([web.md §5](web.md#5-acceso-remoto-desde-el-escritorio)). |
| Comprobación de Access | `classify_access`, `AccessCheck` (`capy_core::tunnel`) | Peticiones sin credenciales a `/` y `/ws` del dominio del túnel, para conservarlo solo si las dos redirigen al login de Cloudflare Access de ese dominio ([web.md §5](web.md#5-acceso-remoto-desde-el-escritorio)). |
| Túnel rápido (de capy-web) | `cloudflare-quick`, `cloudflared_quick_args`, `classify_quick_access`, `QuickLine` (`capy_core::tunnel`), `quickTunnelRequest`, `QUICK_TUNNEL_LIMITS` (`app/src/lib/web-access.js`) | Túnel de Cloudflare experimental, sin dominio propio (`https://<aleatorio>.trycloudflare.com`), con lista de correos o, tras una confirmación roja, público con solo el token ([web.md §5](web.md#5-acceso-remoto-desde-el-escritorio)). |
| Puerto expuesto | `Exposure`, `PortTunnels`, `port_expose_*` (`app/src-tauri/src/portexpose.rs`), `capy.openExpose`, `capy.exposedPorts` | Puerto de desarrollo de esta máquina que la sección Ports publica con Tailscale o Cloudflare, sin token propio (D48, [web.md §5](web.md#exponer-puertos-de-desarrollo-d48)). |
| capy-ports | `PORTS_TUNNEL`, `cloudflared_ingress` (`capy_core::tunnel`) | Túnel con nombre de Cloudflare, aparte del de `capy-web`, que sirve todos los puertos expuestos con dominio propio, una regla de ingress por puerto (subdominio `dev-<puerto>`); se reinicia al agregar o quitar uno (D48). |
| Dominio propio (de capy-web) | `web_cloudflare_setup`, `zone_of`, `parse_zones`, `parse_cert_pem`, `check_route_output` (`capy_core::tunnel`), `splitHostname`/`joinHostname` | Variante de Cloudflare con sesión de `cloudflared`: capy crea el túnel con nombre y lo enruta a un subdominio de una zona del usuario, detrás de Access ([web.md §5](web.md#5-acceso-remoto-desde-el-escritorio)). |
| Configuración de Cloudflare | `CloudflareConfig` (`capy_core::tunnel`), `web_cloudflare_config_get`/`_set`, `secrets` (`app/src-tauri/src/secrets.rs`) | Túnel, dominio, correos y elección del túnel rápido, guardados en el llavero del sistema ([web.md §5](web.md#5-acceso-remoto-desde-el-escritorio)). |
| Subida para agentes | `stage_upload` (`capy-host/src/upload.rs`), `POST /capy-upload/<clave>`, `MAX_UPLOAD_BYTES` | Imagen o archivo que el navegador pega, suelta o adjunta en una terminal: se guarda en una carpeta privada de `/tmp/capy-prompts` y se escribe su ruta para el agente ([web.md](web.md)). |
| Atajos reservados del navegador | `BROWSER_RESERVED` (`app/src/keymap/keymap.js`) | Atajos que el navegador se queda (`Ctrl+W`, `Ctrl+T`, `Ctrl+Tab`, `Ctrl+1…9`…); en `capy-web` no se asignan y sus acciones quedan en la paleta. |
| Vista compacta | `view.compact`, `nextView` (`app/src/lib/viewport.js`), `PanelSwitcher` | Forma de `capy-web` en un teléfono: un panel a la vez y las barras laterales como cajones. Es local de ese navegador y no cambia el layout compartido (D55, [web.md §7](web.md#7-teléfonos-y-pantallas-táctiles)). |
| Barra de teclas | `TouchKeys`, `TOUCH_KEYS` (`app/src/terminal/touch.js`) | Fila bajo la terminal, en pantallas táctiles, con las teclas que le faltan al teclado del teléfono. Ctrl y Alt valen para una sola tecla. |
| Entrada en vivo | `LiveInput` (`app/src/terminal/ime.js`) | Escritura táctil en la terminal: cada cambio del campo de texto se envía como la diferencia (borrados y texto nuevo) con lo que la shell ya recibió. |
| Handoff (continuar en otro Space) | `HandoffModal`, `handoffTargets`, `handoffLine`, `capy_core::handoff::Summary`, `HandoffSummary` | Reanudar la conversación de un agente en otro Space de la misma máquina, viendo antes qué deja en su repo ([architecture.md D44](architecture.md#5-decisiones-d1dn)). |
| Delegación | `skills/capy-delegate`, `capy-delegate.mjs`, `repo.sh`, `agent.sh` | Trabajo de un agente que se muda a otra máquina por SSH y vuelve: estado de git, conversación y nota de traspaso, con un plan que aprueba el usuario; puede dejar `capy-web` en marcha allí (D60) ([architecture.md D59](architecture.md#5-decisiones-d1dn)). No es el handoff, que es dentro de la misma máquina. |
| Recuperación de terminales | `SavedTerminalSession`, `RecoveryStore`, `TerminalRecoveryStore` | Metadatos de agentes activos (`sessions.json`) y salida ANSI (`<id>.ansi`) guardados en `$XDG_STATE_HOME/capy/terminals/` para retomar sesiones tras un reinicio. Ver [daemon.md §1](daemon.md#1-ciclo-de-vida). |
| Imagen pegada remota | `term_paste_image`, `wantsRemoteImagePaste`, `capy_core::paste` | `Ctrl+V` en un agente de un espacio SSH con una imagen en el portapapeles local: capy la escribe como PNG en `/tmp/capy-prompts/` del servidor y pega su ruta. |
| Passthrough | `Ctrl+Alt+Shift+K` | Modo en que todas las teclas van a la terminal (vim o tmux anidados). |

## Editor y archivos

| Término | Código | Definición |
| --- | --- | --- |
| Versión esperada | `file_version`, `capy-core::fs` | `mtime + hash` del archivo al leerlo. Guardar solo escribe si no cambió; si cambió, el usuario elige sobrescribir, recargar o comparar. |
| Verificación de frescura | `externalChangeAction`, `createFileTracker` (`app/src/lib/freshness.js`) | Comparar la versión que muestra un editor o visor con la del disco al montarse y al recuperar el foco, por si se perdió un evento `file-changed` ([domain-model.md §2](domain-model.md#2-buffer-del-editor)). |
| Hot exit | `backups` (`capy-core::backups`) | Respaldo de los buffers sin guardar en `~/.local/state/capy/backups/`, que vuelven marcados al reabrir. |
| Hibernación | `HIBERNATE_AFTER_MS` (`app/src/editor/states.js`) | Un editor oculto más de 45 s **y sin cambios** libera su `EditorView`. Un editor con cambios nunca hiberna. |
| Marcas de git en el margen | `gitChanges`, `setGitBase` (`app/src/editor/decorations.js`) | Barras del editor que comparan el buffer con el **index** de git: nuevas, modificadas o eliminadas. Ajuste `editor.gitGutter`. |
| Colores de corchetes e indentación | `bracketColors`, `indentColors` (`app/src/editor/decorations.js`) | Color por nivel de anidamiento de `()[]{}` y fondo por nivel de sangría, solo en las líneas visibles. Ajustes `editor.bracketColors`, `editor.indentColors`. |
| Índice del espacio | `FileIndex` (`capy-core::index`) | Rutas del espacio para `Ctrl+P` (respeta `.gitignore`, máximo 200 000). |

## Notas

| Término | Código | Definición |
| --- | --- | --- |
| Nota | `.carpi` (`crates/capy-note`, `app/src/notes`) | Zip con texto con formato, imágenes, medios e historial, en un panel nativo `note` (no es un plugin). El editor y el formato son de carpinote (D51, [notes.md](notes.md)). |
| CapyHost | `app/src/notes/capyHost.js`, `createCapyHost` | Implementación de `NoteHost` para capy: conecta el editor de carpinote con los comandos `note_*` y los diálogos nativos ([notes.md §2](notes.md#2-arquitectura)). |
| Bloque / Run / Chip | `doc.json` | Bloque: párrafo, título, lista, cita, código, tabla (con `colWidths` y `cellWrap`) o divisor. Run: tramo de texto con formato. Chip: referencia a un adjunto (imagen, video o audio). |
| Archivo asociado | `chip.image.files`, `files` en `doc.json` | Archivo extra vinculado a un chip (por ejemplo, datos del editor multimedia). Se guarda con el mismo prefijo `NN-` que su chip, no cuenta como adjunto ni se muestra como imagen. Ver [notes.md §1](notes.md#compatibilidad-hacia-adelante). |
| Formato v3 / v4 | `FORMAT_VERSION`, `MEDIA_DOC_VERSION` | v3: solo imágenes. v4: con video o audio. El formato lo define carpinote: `FORMAT_VERSION` en `carpinote-core` y `MEDIA_DOC_VERSION` en `packages/editor`. |
| Staging | `stage_dir` | Carpeta temporal de un panel de nota (`$XDG_STATE_HOME/capy/notes/<panelId>/`) con assets (`load-<entrada>-<seguro>`/`hist-<short>-<seguro>`/nuevos), `.original.capynote`, `history.bundle` y caché remota. Vive mientras exista el panel. |
| Borrador | `drafts/<draftToken>.json`, `drafts/<draftToken>.assets/` | Snapshot de una nota con cambios sin guardar y sus adjuntos, guardado por documento para sobrevivir a reinicios ([notes.md §3](notes.md#3-staging-e-historial)). |
| Checkpoint | `carpinote_history::checkpoint` (`capy_note::history`) | Commit en el repositorio git en memoria del panel tras 700 ms sin escribir o una acción estructural. Máximo 80. Viaja en `history.bundle`. |
| Historial nativo | `carpinote-history`, `capy_note::history` | Historial git en memoria con `main` y `refs/capy/tip` en hosts nativos (capy y carpinote); sin CLI `git` ni repo en disco. El build web conserva `history.bundle` opaco. Ver [notes.md §3](notes.md#3-staging-e-historial). |
| Exportar prompt | `note_export_prompt`, acciones del host | Escribe la nota como `prompt.md` con assets en `/tmp/capy-prompts/`: «Exportar prompt» copia su ruta y «Pegar en la terminal de un agente» la pega tras confirmar, sin Enter. |

## Extensión y aspecto

| Término | Código | Definición |
| --- | --- | --- |
| Plugin | `plugin.json` + `index.js` | Módulo ES de confianza con manifiesto y permisos aplicados en Rust. Aporta secciones del sidebar y tipos de mascota (estos sin código). Ver [plugins.md](plugins.md). |
| Mascota | `pets.json`, `app/src/pets/` | Animación que pasea sobre el borde inferior de las tarjetas y se arrastra con el mouse. Opt-in con `pets.enabled`; máximo 20. Ver [domain-model.md §6](domain-model.md#6-mascotas). |
| Tipo de mascota | `contributes.pets`, `<plugin>/<mascota>` | Animaciones (filas de un sprite sheet o SVG vivos) que aporta un plugin. Diez vienen en el plugin `pets`; la skill `skills/pet-creator` crea más. |
| SVG vivo | variante `{ svg, duration }`, `img.live` en `PetLayer.svelte` | Variante de una animación de mascota hecha con un SVG que se anima solo con `@keyframes` de CSS y se muestra como `<img>` (D36). |
| Rig | `skills/pet-creator/examples/rig.py` | Partes de una mascota (cuerpo, cabeza, patas, cola…) dibujadas una vez y movidas por poses que se muestrean en los `@keyframes` de un SVG vivo. |
| Tile | `contributes.tiles`, `<plugin>/<tileset>/<tile>` | Bloque de 16 px (por `pets.size` en pantalla) que el usuario dibuja para que las mascotas caminen encima: sólido (plataforma de un solo sentido), decorativo o comida (`food`: las mascotas la comen y desaparece). |
| Dieta | `"diet"` de la mascota, `food: "<categoría>"` del tile | Categorías de comida que come una mascota: la capibara plantas, los gatos pescado, carne y leche, el patito plantas, semillas y bichos. |
| Estructura | `contributes.structures`, `pets-structures.json` | Conjunto de tiles con nombre que se coloca de una vez en el modo construcción: viene en un plugin o la guarda el usuario desde una selección. |
| Agua | `liquid: true` del tile, `liquidFloors`, estado `swim` | Tile cuya superficie es un piso al que solo entran las mascotas con `"swims": true`; las demás la evitan y, si caen, nadan a la orilla. |
| Tile de descanso | `rest: true` del tile, `restSpots`, estado `curl` | Almohadón, canasta o alfombra donde las mascotas van a acurrucarse. |
| `capy pet` | `capy_core::petctl`, `app/src/pets/control.js`, evento `pet-control` | CLI para que un agente o el usuario hable con las mascotas desde una terminal: listar, hacerlas hablar, emotes, vincular. |
| `capy ui` / `capy mcp` | `assets/control/commands.json`, `capy_core::control`, `app/src/control/handlers.js`, evento `ui-control` | Las dos entradas, consola y MCP, para que un agente o script muestre cosas en la ventana ([domain-model.md §7](domain-model.md#7-control-desde-la-consola-y-por-mcp)). |
| Marca | `app/src/control/marks.js`, `MarksBar.svelte` | Archivo que un agente señala en el explorador, con color y nota. |
| Mascota que sigue a un agente | `link` de la mascota, `linkPet`, `mood` | Mascota vinculada a una terminal: camina mientras el agente trabaja, salta con un «!» cuando espera y festeja cuando termina. |
| Acariciar | `pets.petting`, `petGesture`, estado `pet` | Modo en el que pasar el mouse de un lado a otro sobre una mascota la acaricia. |
| Mascota voladora | `"flies": true`, estado `fly` | Mascota que a veces despega, recorre unos puntos en el aire y aterriza en otro piso. Ninguna de las incluidas vuela; la usan las mascotas propias. |
| Mundo de tiles | `pets-world.json`, `app/src/pets/world.js` | La grilla de tiles, una sola para todos los espacios, sobre toda la ventana. Guarda el tamaño de ventana para el que se armó (`ref`). |
| Isla | `islands`, `project` | Grupo de tiles que se tocan por lado o esquina. Al cambiar el tamaño de la ventana se mueve entera conservando su posición relativa ([architecture.md D34](architecture.md#5-decisiones-d1dn)). |
| Modo construcción | `pets.build`, `TileLayer.svelte` | Modo en el que los clics pintan o borran tiles en vez de llegar a los paneles. `Esc` sale. |
| Plugin incluido | `plugins/` → `include_dir!` | Plugin embebido en el binario y escrito en `$XDG_STATE_HOME/capy/plugins/` al arrancar. Uno del usuario con el mismo id lo reemplaza. |
| Medidor de disco | `pickDisks`, `DF_ARGV` (`plugins/system-monitor/disks.js`) | Ocupación de un disco local real en el plugin System, leída con `df` cada 30 s en la máquina del espacio ([plugins.md §5](plugins.md#5-plugins-incluidos)). |
| Permiso | `exec:<programa>`, `system`, `terminal` | Capacidad que el manifiesto declara y Rust verifica en cada llamada. |
| Tema de VS Code | `theme_load`, `vscode-theme.js` | JSON de tema importado. Solo pinta la terminal, el código, git y los diffs; nunca la interfaz. |
| Token de diseño | `--bg-card`, `--accent`… (`app/src/theme.css`) | Variables CSS de la paleta neutra de capy. El panel de notas mapea los tokens `--cn-*` de carpinote a estos en `.capy-note`. Ver [design.md](design.md). |
| Clave de traducción | `t("Cerrar panel")` | El texto en español **es** la clave; `locales/en.js` lo traduce. Ver [i18n.md](i18n.md). |
| Ícono de la app | `ui.appIcon` | Asoma (`peek`, por defecto), Onsen o Yuzu. |
| Lanzador web | `web_launch`, `WebLauncher.svelte` | Abre un link en un navegador Chromium instalado, con un perfil, como app o en sesión limpia. Recuerda navegador y perfil por dominio (hasta 200) y se abre también al pegar un link en la paleta. |
| Reporte de sesión | `report`, `reports.js` | Lo que un agente dice de su trabajo por MCP o `capy ui` (D56): tarea, pregunta pendiente, fin y subagentes. |
| Pregunta de un agente | `ask`, `kind: "question"`, `questions.js`, `Shelf` | Decisión que un agente pide con contexto, opciones y un editor para responder (D68). La respuesta llega a su terminal como un mensaje del usuario. |
| Tablero de un agente | `board`, `kind: "board"`, `LiveBoards`, `board.rs` | Explicación que un agente muestra en un panel: Markdown y una parte viva que corre en un proceso aparte, sin red (D69). No confundir con un panel web, que es una página real en Chrome (D61). |
| Sesión del agente | `agent_profile`, `isAgentProfile` | Perfil temporal `agent.<terminal>` de la página web que controla un agente (`web-…`, D57), con permiso del usuario y separado de los demás perfiles. |
| Panel de navegador | `kind: "browser"`, `BrowserPanel.svelte`, `capy_core::browser::Pool` | Página de un navegador Chromium instalado, sin ventana, dibujada en un panel, con un perfil de capy o una sesión limpia (D61, [domain-model.md §1](domain-model.md#1-espacio-de-trabajo)). |
| Panel web | `webPanels.list`, `parseWebPanel` (`app/src/browser/webPanels.js`) | Dirección guardada con nombre que se abre desde la paleta en un panel de navegador o, con `window`, en una ventana del navegador del usuario. |
| Perfil de capy (navegador) | `<estado>/browser/<navegador>/<perfil>` | Perfil propio de los paneles de navegador, aparte de los del usuario. |
