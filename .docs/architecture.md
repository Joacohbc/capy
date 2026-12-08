# Arquitectura

## 1. Procesos

```mermaid
flowchart LR
  subgraph UI["capy (proceso UI, app/src-tauri)"]
    WV["WebView WebKitGTK: shell Svelte 5 (app/src)"]
    CMD["Comandos Tauri (adaptadores finos)"]
    CORE["capy-core / capy-note (sin Tauri)"]
    DC["Cliente del daemon (daemon.rs)"]
    PH["Host de plugins (plugins.rs + capy-plugin://)"]
  end
  subgraph D["capyd (daemon headless)"]
    HUB["Hub: sesiones y suscriptores"]
    TERM["capy-term: alacritty_terminal + codec de frames"]
    AG["Detector de agentes (1 s)"]
    PTY["PTY + procesos hijos"]
  end
  WV -- "invoke + Channel (frames binarios)" --> CMD
  WV -- "import ES" --> PH
  CMD --> CORE
  CMD --> DC
  DC -- "socket Unix 0600: capy-proto" --> HUB
  HUB --> TERM
  HUB --> AG
  TERM --> PTY
```

- **`capyd`** es el único dueño de las PTY y del estado de las terminales. La UI puede cerrarse, colgarse o reiniciarse (por idioma o actualización) y las terminales siguen vivas. Protocolo y ciclo de vida en [daemon.md](daemon.md).
- **La UI** lanza `capyd` si no responde (`setsid`, sin terminal de control) y se reconecta sola.
- **El WebView** solo habla con Rust por comandos Tauri y canales. No toca el disco ni procesos de forma directa.

## 2. Módulos

| Ruta | Responsabilidad | Regla de dependencia |
| --- | --- | --- |
| `crates/capy-term` | Emulación (`alacritty_terminal`), codificación de las filas modificadas en frames y serialización ANSI (`serialize_ansi`). Sin IO. | No depende de ningún otro crate de capy. |
| `crates/capy-proto` | Mensajes `ClientMsg` / `DaemonMsg`, framing (`u32` LE + `postcard`), `PROTOCOL_VERSION`, ruta del socket. | Solo `serde` y `postcard`. |
| `crates/capy-rpc` | Operaciones de espacio para local y SSH. `ops`: la macro `workspace_ops!` declara cada operación una vez y genera `Call`/`Reply` (postcard tipado, sin JSON) y el trait `Workspace`; `local::LocalWorkspace` es la única implementación real (la usa la UI para este equipo y `capyd --workspace-stdio` en el servidor); `ops::RemoteWorkspace` la reenvía por `client::RpcClient`; `poll` muestrea y empuja cambios; `server` es el worker (`WORKSPACE_RPC_VERSION`). | `capy-core`, `serde` y `postcard`. Independiente de `PROTOCOL_VERSION`. |
| `crates/capyd` | Binario del daemon: socket, `Hub`, sesiones, detección de agentes, recuperación, puente `--stdio` y worker `--workspace-stdio`. Test de integración en `crates/capyd/tests/daemon.rs`. | `capy-term` + `capy-proto` + `capy-rpc`. Nada de lógica de UI. |
| `crates/capy-core` | Servicios de la UI sin Tauri: `fs`, `files`, `git`, `search`, `index`, `config`, `state`, `backups`, `recovery`, `theme`, `sysinfo`, `appicons`, `env`. | Sin Tauri: todo se testea con `cargo test`. |
| `crates/capy-note` | Formato `.capynote` (zip) e historial git. Compartido con el editor multimedia (D23). | Sin Tauri. |
| `app/src-tauri` | Binario `capy`: `#[tauri::command]` finos sobre `capy-core`, `capy-note` y el cliente del daemon; host de plugins; actualizaciones; foco; lanzador web. | Adaptador: la lógica testeable va a un crate. |
| `app/src` | Shell Svelte 5. Módulos puros (`model.js`, `workspace.js`, `keymap.js`, `doc.js`…) con sus tests Vitest al lado, y componentes `.svelte` que los usan. | Lógica pura fuera de los `.svelte`. |
| `plugins/` | Plugins incluidos (`system-monitor`, `ports-monitor`, `docker-monitor`, `ai-usage`), embebidos con `include_dir!`. | Solo la API `capy` ([plugins.md](plugins.md)). |
| `bench/` | Puertas de rendimiento y capturas en Xvfb. | — |

## 3. Persistencia y configuración

| Qué | Dónde | Cómo |
| --- | --- | --- |
| Configuración del usuario | `$XDG_CONFIG_HOME/capy/` (`~/.config/capy/`): `settings.json`, `keys.json`, `aliases.json`, `agents.json`, `themes/`, `plugins/` | `ConfigStore` vigila la carpeta y emite `config-changed`; la UI recarga en caliente. `settings.json` acepta comentarios. |
| Estado de la UI | `$XDG_STATE_HOME/capy/` (`~/.local/state/capy/`): `workspace.json`, `palette.json`, `ui.json`, `pets.json`, `pets-world.json`, `pets-structures.json`, `space-sync.json` | `StateStore`: escritura atómica (tmp + `rename`). Un JSON corrupto se renombra a `.json.bak` y se arranca limpio. La UI guarda el workspace con debounce de 400 ms. |
| Layout de los Spaces de un host | `$XDG_STATE_HOME/capy/spaces/<space.id>.json` **en la máquina donde corre el Space** (`{ id, rev, savedUnix, json }`) | `capy_core::space_state::SpaceStore`, por `capy-rpc` (`SpaceState*`). Escritura atómica bajo `flock` en `spaces/.lock` (cada cliente SSH tiene su propio worker), tope de 1 MiB, `id` `[A-Za-z0-9_-]{1,64}`. Un guardado con revisión vieja devuelve la copia actual; cerrar un Space deja una marca de borrado (`deleted`) en vez de borrar el archivo; un `flock` ocupado más de 2 s falla en vez de colgar al worker (D41). |
| Buffers sin guardar | `$XDG_STATE_HOME/capy/backups/` | Máximo 50 archivos y 20 MB; se descartan los más viejos. Se borran al guardar o descartar. |
| Staging de notas | `$XDG_STATE_HOME/capy/notes/<panelId>/` | Ver [notes.md §3](notes.md#3-staging-e-historial). |
| Recuperación de terminales | `$XDG_STATE_HOME/capy/terminals/` (`sessions.json`, `<sessionId>.ansi`) | Carpeta `0700`, archivos `0600`. IDs de conversación de agentes y salida ANSI (tope 2 000 líneas / 512 KB, máx. 64 sesiones). Se limpia desde la paleta («Terminal: limpiar historial guardado») o borrando la carpeta. |
| Plugins incluidos | `$XDG_STATE_HOME/capy/plugins/` | Reescritos desde el binario en cada arranque. |
| Sockets | `$XDG_RUNTIME_DIR/capy/` (`capyd.sock`, `ui.sock`, `capyd.lock`, `capyd.pid`) | Carpeta `0700`, socket `0600`. Sin `XDG_RUNTIME_DIR`: `/tmp/capy-<uid>/`. |

## 4. Mecanismos transversales

- **Eventos del backend al WebView:** `config-changed`, `fs-changed` (explorador), `file-changed` (archivos abiertos), `git-changed` (repo del espacio). Los watchers tienen tope de carpetas (`fs::MAX_WATCHED_DIRS` = 256, `git::MAX_WATCHED_DIRS` = 1024).
- **Frames de terminal:** `capyd` produce bytes con `capy-term`; la UI los pasa al WebView como `ArrayBuffer` por un `Channel` sin decodificarlos; `app/src/terminal/renderer.js` los dibuja en canvas.
- **Escritura de archivos del usuario:** siempre con versión esperada ([domain-model.md §2](domain-model.md#2-buffer-del-editor)).
- **Herramientas externas por CLI:** `git` (`--porcelain=v2 -z`), `gh`, `docker`, `curl` (actualizaciones), `code`. Nunca por una shell: siempre `argv`.
- **Idioma:** español como clave de traducción ([i18n.md](i18n.md)).
- **WebKit:** `platform::configure_webkit()` pone `WEBKIT_DISABLE_COMPOSITING_MODE=1` salvo con `CAPY_GPU_COMPOSITING=1` (D17).
- **Una sola instancia enfocable:** la primera ventana escucha en `ui.sock`; `capy --focus` le pide traerse al frente (en X11 con `_NET_ACTIVE_WINDOW`). `capy pet …` usa el mismo socket para controlar las mascotas (D35).

## 5. Decisiones (D1–Dn)

| # | Decisión | Por qué |
| --- | --- | --- |
| D1 | **Tauri v2 + Svelte 5 + CodeMirror 6** | Validado con un prototipo: ~231 MB, terminal fluida y velocidad de desarrollo web. Electron se descartó por RAM. |
| D2 | **Terminal emulada en Rust** (`alacritty_terminal`) dibujada en canvas | Reduce el IPC ~97× frente a mandar los bytes crudos; sin parser JS; el historial vive en Rust. xterm.js se descartó. |
| D3 | **Daemon `capyd` separado**, dueño de las PTY | Las terminales y los agentes sobreviven a la UI; se puede reiniciar la UI para liberar RAM. |
| D4 | La v1 es **solo local**; el protocolo ya sirve sobre un túnel SSH | Alcance acotado sin cerrar el modo remoto. |
| D5 | **Plugins de confianza** (solo propios): módulos ES con manifiesto y permisos aplicados en Rust | Rápido de construir; aislar cada plugin no compensa mientras no haya plugins de terceros. |
| D6 | **Layout Espacio → Pestaña → árbol de splits → Panel** (como Herdr) | Terminales, editores y visores son paneles iguales que se mezclan. |
| D7 | **Auto-tiling por el lado más largo** | `Alt+N` (nueva terminal) siempre divide bien. |
| D8 | **Atajos: Super = sistema, Alt = paneles, Ctrl = pestañas y app**, por tecla física | Respeta Cinnamon (`Alt+1..5`, `Ctrl+Alt+flechas`, `Super+*`) y la shell; igual en teclado US o ES. |
| D9 | **Editor sin LSP** en la v1 | Un LSP pesa cientos de MB. |
| D10 | **Agentes: estado + notificaciones**, detectados en el daemon | Sin acoplarse a los hooks de cada CLI. |
| D11 | **Git por el CLI de `git`** (`--porcelain=v2 -z`), no libgit2 | Respeta la config, los hooks y las credenciales del usuario. |
| D12 | **Paleta con 4 modos** como núcleo de la navegación | Pedido explícito. |
| D13 | **Restaurar todo**, con backup de los buffers sin guardar | Igual que el *hot exit* de VS Code. |
| D14 | **Material Icon Theme** desde el paquete npm `material-icon-theme` | Mismo mapeo que VS Code; los SVG se cargan bajo demanda ([third-party.md](third-party.md)). |
| D15 | **Temas importados de VS Code** (JSON) | Reutiliza el ecosistema de temas. Desde D26 solo pintan terminal, código, git y diffs. |
| D16 | **Config en JSON** dentro de `~/.config/capy/` con recarga en caliente | Versionable en git y editable a mano. |
| D17 | **Compositing de WebKit desactivado por defecto** | Medido: −100 MB con NVIDIA y sin pérdida para esta UI. `CAPY_GPU_COMPOSITING=1` lo reactiva. |
| D18 | **Búsqueda con las librerías de ripgrep** (`grep-searcher`, `ignore`) y archivos difusos con `nucleo-matcher` | Sin depender de `rg` ni `fd` instalados; con streaming y cancelación. |
| D19 | **Una sola ventana** por instancia | Simplifica la restauración y el estado. |
| D20 | Nombre **`capy`**, daemon **`capyd`**, logo de capibara en SVG | Elegido por el usuario. |
| D21 | **Notas como panel nativo** `note`, no como plugin | La API de plugins solo ofrece secciones de sidebar; una nota necesita un panel, I/O binario, portapapeles de imágenes y teclado de editor. Ampliar la API para un solo caso no compensa. |
| D22 | Extensión **`.capynote`**, el mismo zip v3 que `.hnote` | Nombre propio con contenido compatible: las notas de Herdr se abren sin convertir. |
| D23 | El formato vive en el crate **`capy-note`** | Lo comparten capy y el editor multimedia; el v4 se define una sola vez. |
| D24 | Video y audio en un **formato v4 común** con el editor multimedia | Una sola nota con texto, imágenes y medios. |
| D25 | **Interfaz en español e inglés**, con el texto en español como clave | No hay que inventar claves y el código se lee como la UI. El idioma se fija al arrancar y cambiarlo recarga la ventana; las terminales sobreviven porque viven en `capyd`. |
| D26 | **Estilo visual propio**: paleta neutra, tarjetas flotantes y fuentes incluidas; el tema de VS Code no toca la interfaz | Aspecto curvo y minimalista (referencia: Herdr), igual en cualquier equipo ([design.md](design.md)). |
| D27 | **Auto-actualización solo de binarios de CI** (`CAPY_RELEASE` en compilación) | Un `cargo build` local nunca se reemplaza a sí mismo ([releases.md](releases.md)). |
| D28 | **El instalador valida con `ldd` sobre el binario descargado, nunca usa `sudo` y desinstalar conserva los datos salvo `--purge`** | `ldd` detecta cualquier librería faltante, no una lista que envejece; corta antes de reemplazar una instalación que funciona; el usuario decide qué instala como root y no pierde ajustes ni backups por accidente ([releases.md §4](releases.md#4-instalación)). |
| D29 | **Mascotas y tilesets como contribución de plugin (`contributes.pets`, `contributes.tiles`, solo datos) dibujados por capas nativas**; los tiles son plataformas de un solo sentido en una grilla fija a la ventana; desactivadas por defecto y única animación en bucle | Cualquiera crea una mascota con un JSON y un sprite, sin código ni API nueva: reusa la carga, el override por id y `capy-plugin://` con `inside()`. El dibujo y el arrastre quedan en la UI, con lógica pura testeable (`app/src/pets/`). La excepción a «cero CPU en reposo» es opt-in, va a 30 fps como máximo mientras se mueven y se detiene con la ventana oculta ([domain-model.md §6](domain-model.md#6-mascotas)). |
| D30 | **Espacios remotos por `ssh` del sistema con `capyd` en doble modo (`--stdio` persistente + `--workspace-stdio` efímero sobre `ControlMaster`)**, auto-bootstrap y `capy --askpass` propio | Reutiliza `~/.ssh/config`, `ProxyJump`, `ssh-agent` y llaves FIDO2 sin librerías SSH; multiplexa todo en una conexión TCP; separa las PTYs (`PROTOCOL_VERSION`) del worker de archivos/búsqueda (`WORKSPACE_RPC_VERSION`) para actualizar el binario remoto por `rename` sin matar terminales ni agentes. |
| D31 | **El cliente del worker remoto vive en `capy-rpc::client`, sin Tauri, con transporte inyectable; las suscripciones (`FsWatch`, `FileWatch`, `GitWatch`) son estado que el cliente recuerda y reenvía al reconectar** | Una sola conexión aunque varios paneles pidan a la vez, un lector viejo nunca cierra una conexión nueva (generación), los watchers sobreviven a un corte y avisan cambios perdidos, y los errores de autenticación no se reintentan. Todo probado con un worker en proceso, sin SSH ([daemon.md](daemon.md)). |
| D32 | **Cada operación de espacio se declara una vez (`workspace_ops!`) y se programa contra el trait `Workspace`, con `LocalWorkspace` como única implementación real; el cable es `Call`/`Reply` tipado con `postcard`** | Antes cada comando repetía `match host { local, remoto }` y la lógica de `gh`, `exec` y el export de prompts estaba copiada en la UI y en el worker; los argumentos complejos viajaban como JSON dentro de `postcard`. Ahora una feature nueva se escribe una vez y funciona en local y por SSH, y un cambio incompatible falla al compilar o en el handshake ([add-tauri-command](../.agents/skills/add-tauri-command/SKILL.md)). |
| D33 | **Los datos periódicos del sidebar se suscriben (`capy.watch` → `Poll`) y los muestrea la máquina del espacio, que empuja solo los cambios; `wake` (p. ej. `docker events`) adelanta la muestra** | Con polling desde la UI cada ventana y cada reconexión sumaban consultas por SSH y un comando lento se apilaba (35 `docker ps` colgados en un servidor). Con push el ritmo lo pone el agente remoto, nunca hay dos muestras de la misma suscripción a la vez, por el túnel viaja solo lo que cambió, y al cerrar el worker se cortan los muestreos y sus procesos. |
| D34 | **Las mascotas y los tiles cubren toda la ventana, y el mundo de tiles guarda el tamaño para el que se armó (`ref`) y se dibuja proyectado por islas** | Las mascotas se arrastran y se construye para ellas sobre toda la ventana, con la barra de estado como piso base (`data-pet-ground`). Con una grilla fija al origen, achicar la ventana escondía las construcciones de la derecha y de abajo; escalar la grilla deformaría las estructuras. Mover cada isla entera a la misma fracción del espacio libre (juntando las que se tocarían) las mantiene visibles, intactas y sin pisarse, y como lo guardado no cambia, volver al tamaño anterior restaura el armado ([domain-model.md §6](domain-model.md#6-mascotas)). |
| D35 | **Los agentes controlan las mascotas con la CLI `capy pet …` sobre `ui.sock`, no con un servidor MCP** | Cualquier agente que corre en una terminal de capy ya puede ejecutar comandos, y `CAPY_SESSION_ID` le dice a la CLI en qué terminal está, así que llega a la mascota vinculada sin nombrarla. Un MCP exigiría configurarlo en cada CLI de agente y mantener un proceso más. El pedido se valida en Rust (`capy_core::petctl`), la ventana lo resuelve con una función pura (`app/src/pets/control.js`) y responde por `pet_control_reply`. Solo funciona en la máquina local: las terminales SSH no ven `ui.sock`. |
| D36 | **Una variante de mascota puede ser un SVG vivo (`svg`, `duration`): un archivo por estado, animado con `@keyframes` de CSS dentro del SVG y mostrado como `<img>`** | Un sprite sheet necesita muchos frames por fila para verse fluido y cada frame repite el dibujo entero; con keyframes el dibujo está una sola vez y cada parte del rig se mueve por pasos (`steps(1, end)` entre poses muestreadas): una animación continua se repinta en cada frame de pantalla y triplicaba la CPU; por pasos, una docena de mascotas cuesta cerca de un 50 % más que con sprite sheets en render por software. Como `<img>`, el SVG no corre scripts ni carga recursos externos, así que no amplía lo que un plugin de solo datos puede hacer, y la capa no tiene que avanzar frames: solo carga el archivo de nuevo (URL con `?run=N`, `liveUrl`) cada vez que la mascota entra en un estado. Se descartó insertar el SVG en el DOM (inline o `<object>`), que permitiría scripts y estilos que se filtran a la UI. `validate.mjs` rechaza archivos con scripts o referencias externas; los sprite sheets siguen soportados ([plugins.md §2](plugins.md#mascotas-contributespets)). |
| D37 | **Los enlaces OSC 8 viajan en un bloque al final del frame, y los modos 1002/1003 en bits nuevos del encabezado; el resto del formato no cambia** | La UI se actualiza sin reiniciar `capyd` (D3), así que una UI nueva convive con un daemon viejo y al revés. Con el bloque al final, un decodificador viejo se detiene antes y uno nuevo ve que falta (`links: null`) y sigue detectando URL en el texto; marcar las celdas con un bit de estilo y pedir la URI con un mensaje nuevo habría obligado a subir `PROTOCOL_VERSION` y cerrar las terminales. Abrir un enlace pasa por `open_url` (solo `https` y `http` local) o por el editor para `file://`: la salida de la terminal no es de confianza y nunca llega a `xdg-open` con otro esquema ([daemon.md §4](daemon.md#4-frames)). |
| D38 | **La vista previa de GitHub Markdown usa `gh api` (con respaldo `curl`) en `mode: "markdown"` y carga `github-markdown-css` bajo demanda separado del visor local** | Reutilizar `gh` (5 000 req/h autenticado por `stdin`) y `curl` (60 req/h sin sesión) evita sumar un crate HTTP al binario. `mode: "markdown"` coincide con los README de repositorio (a diferencia de `gfm`, que inserta `<br>` en cada salto de línea). Activar el modo es opt-in por panel para no subir archivos locales sin permiso; el HTML pasa por `sanitizeGithubHtml` ([security.md §3](security.md#3-contenido-no-confiable)) y se renderiza sobre `.markdown-body` con `github-markdown-css` cargado bajo demanda, completamente separado de `.md` para no mezclar estilos ni afectar el arranque. |
| D39 | **La vista previa de un PR nunca hace checkout ni parsea patches: si faltan los commits `baseRefOid` o `headRefOid`, se traen con `git fetch --no-tags --no-write-fetch-head <remoto> pull/<N>/head <baseRefOid>` y todo lo demás sale de git local, igual que Comparar (merge-base, `base…head`)** | Cambiar de rama para mirar un PR toca el working tree del usuario y puede pisar cambios sin commitear. Traer solo objetos no crea ramas, refs ni `FETCH_HEAD` y no toca el working tree; git los limpia con el tiempo si nada los referencia. `pull/<N>/head` existe en el repositorio base de GitHub también para PRs de forks. Con los commits locales el diff es exacto (archivos completos, números de línea reales, renombres) y PRs y Comparar comparten un solo camino (`git_compare_*`). El remoto es el que apunta al repositorio del PR o, si no hay ninguno, su URL HTTPS; el fetch nunca pide credenciales y se corta a los 90 s (`PR_FETCH_TIMEOUT`). Se descartó reconstruir los lados desde `gh pr diff`: solo daba los hunks, con números de línea relativos y un parser de unified diff frágil. La vista multi-archivo solo mantiene montados los editores de las tarjetas cercanas a la vista para no crecer en RAM con PRs grandes. |
| D40 | **`capyd` admite varios clientes en una sesión: el frame sale completo si hay más de un suscriptor o si el último frame lo leyó otro cliente, y la PTY toma el tamaño del cliente activo (el último que escribió, hizo `Spawn` o `Attach`, como `window-size latest` de tmux)** | Las filas modificadas son un único registro de `alacritty_terminal` y leerlo lo vacía: con dos lectores, el segundo recibía un frame vacío y la terminal «desaparecía» al cambiar de foco. Llevar un registro por cliente exigiría copiar el estado del emulador; con un solo cliente (el caso normal) el frame sigue incremental y no hay costo. Para el tamaño se descartó «el más chico» (achica todo al celular) y «cada cliente adapta sin redimensionar» (los TUI dibujan para un solo tamaño). Un `Resize` de un cliente no activo se guarda y se aplica cuando escribe; si el activo se va, toma el control otro suscriptor. Scroll y selección quedan compartidos, como el modo copia de tmux. No cambia ningún mensaje: `PROTOCOL_VERSION` sigue en 4. |
| D41 | **El layout de un Space SSH (pestañas, splits, paneles y sus `sessionId`) se guarda también en su host, con número de revisión; el cliente lo concilia con un merge a tres vías por `id` de panel** | Antes vivía solo en el `workspace.json` del cliente: otro equipo veía las terminales vivas del host pero no el layout, y no podía retomar el trabajo. El host es el único lugar que todos los clientes comparten, así que es el dueño. `workspace.json` sigue guardando la lista de Spaces y una copia de cada uno para arrancar sin red. Cada guardado lleva la revisión en que se basó; si otro cliente guardó antes, el host la rechaza y devuelve su copia. La base del merge es la última copia en la que cliente y host coincidieron (`space-sync.json`): sin ella no se distingue un panel nuevo de uno que el otro equipo cerró. Gana la estructura del host; lo agregado acá se conserva (una pestaña nueva tal cual; un panel nuevo en una pestaña compartida, en la pestaña «Recuperados»), y un panel con cambios sin guardar nunca se descarta. Pestaña activa, orden de uso y toggles de vista son de cada cliente y no cuentan como cambio. Se sincroniza al conectar el host, al recuperar el foco de la ventana y con cada guardado. Cerrar un Space deja en el host una **marca de borrado** con revisión mayor en vez de borrar el archivo: así las revisiones nunca se reutilizan, y otro equipo que todavía lo tiene se entera de que se cerró en lugar de recrearlo (si tiene cambios sin guardar, lo conserva y lo vuelve a escribir). Si el host no responde al cerrar, el borrado queda pendiente en `space-sync.json` y se envía al reconectar. Los paneles flotantes son de cada cliente y no cuentan como cambio. Spaces locales: sin cambios. `WORKSPACE_RPC_VERSION` 7 → 8. |
