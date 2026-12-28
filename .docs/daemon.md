# Daemon `capyd` y protocolo `capy-proto`

`capyd` es el dueño único de las PTY y del estado de las terminales ([architecture.md D3](architecture.md#5-decisiones-d1dn)). Es mínimo a propósito: sin lógica de UI, para que un cambio de la interfaz no obligue a reiniciarlo ni a cerrar las terminales.

## 1. Ciclo de vida

- **Arranque:** la UI (`crates/capy-host/src/daemon.rs`) lo lanza con `setsid` si el socket no responde. Flags: `--socket <ruta>`, `--state-dir <ruta>` (`$XDG_STATE_HOME/capy/terminals` por defecto), `--scrollback <líneas>` (10 000 por defecto), `--idle-exit-secs <s>` (60 por defecto), `--help`/`-h` y `--version` (imprimen y salen sin tocar el socket), `--protocol-version` (imprime `PROTOCOL_VERSION` y sale), `--workspace-rpc-version` (imprime `WORKSPACE_RPC_VERSION` y sale), `--stdio` (puente transparente `stdin`/`stdout` ↔ `capyd.sock`, auto-lanzando el daemon con `setsid` si no corre; usado sobre SSH) y `--workspace-stdio` (worker efímero de `capy-rpc` para explorador, editor, índice y búsqueda remotos sin tocar las PTYs). La UI habla con el worker mediante `capy_rpc::client::RpcClient` (D31): conexión única bajo concurrencia, reenvío de suscripciones y aviso de cambios perdidos al reconectar, reconexión con espera exponencial (200 ms → 10 s) solo mientras haya algo suscrito, y nunca tras un error de autenticación o de versión. Los comandos `exec` que lanza el worker mueren con él (`PR_SET_PDEATHSIG`). El protocolo del worker es `Call { req, call }` → `Reply { req, reply }` tipado (D32) más suscripciones (`FsWatch`, `FileWatch`, `GitWatch`, `Poll`) y la búsqueda en streaming; cada `Call` corre en su propio hilo. `Poll` (D33) arranca muestreos en el servidor que empujan `Polled` solo cuando el resultado cambia. `WORKSPACE_RPC_VERSION` (hoy 11) sube con cualquier cambio de mensajes y también cuando un cambio de comportamiento del worker debe llegar a servidores que ya tienen `capyd`: la sonda solo reinstala si la versión no coincide.
- **Exclusión:** `flock` sobre `capyd.lock`. Si otro daemon tiene el lock o el socket ya responde, el nuevo sale sin hacer nada.
- **Socket:** carpeta `0700`, socket `0600`, y cada conexión se verifica con `SO_PEERCRED` (mismo uid). Ver [security.md §1](security.md#1-socket-del-daemon).
- **Apagado y recuperación:** sale solo tras 60 s sin sesiones ni clientes (`Hub::is_idle_for`). Al recibir `SIGTERM`, `SIGINT` o `SIGHUP` (apagado o cierre de sesión del SO), congela la limpieza, guarda un volcado base en `$XDG_STATE_HOME/capy/terminals/` (`sessions.json` + `<id>.ansi`, modo `0600`), envía `Ctrl+C` (con segundo envío breve) a las sesiones con agente activo para capturar su comando de reanudación en la salida de la PTY (hasta ~1,2 s), guarda el volcado definitivo y cierra las PTY restantes. Cada 30 s también guarda un snapshot del scrollback de las sesiones vivas. Un apagado del SO señala a todos los procesos de la sesión a la vez, así que shells y agentes pueden morir antes de que `capyd` guarde: la señal se marca al instante (`SHUTDOWN_SIGNALED`) y, fuera de un apagado, una terminal cuyo agente o shell terminó conserva su entrada de recuperación `FORGET_GRACE` (5 s) antes de olvidarse. Al crear una sesión con `CAPY_RESTORE_SESSION=<old_id>` en `SpawnSpec.env` (interceptada y eliminada antes de lanzar la shell), inyecta el `.ansi` guardado y lo borra.
- **Reconexión:** si el socket se cae, el cliente reintenta en segundo plano, reenvía la lista de agentes (`SetAgents`) y emite `reconnected` al WebView.
- **Aislamiento de fallos:** cada sesión corre su bucle de lectura dentro de `catch_unwind`; un panic cierra solo esa sesión.
- **Entorno de las shells:** se quitan las variables que marcan a un agente padre (`CLAUDECODE`, `AI_AGENT`, `CLAUDE_CODE_*`, `CLAUDE_PID`…; `is_inherited_agent_marker`) para que un agente lanzado dentro de capy no herede el contexto de otro.

**Nunca** matar ni reiniciar `capyd` sin pedirlo al usuario: cierra todas sus terminales y agentes.

## 2. Framing y versionado

- Cada mensaje: longitud `u32` little-endian + payload `postcard`. Tope: `MAX_MESSAGE_BYTES` = 16 MB.
- **Saludo:** el cliente manda `Hello { version, client }`. Si `version == PROTOCOL_VERSION`, el daemon responde `Welcome { version, daemon_version }`; si no, responde `Error` con `protocol mismatch` y cierra.
- **Mensaje desconocido** (bien enmarcado pero que no decodifica, de un par más nuevo): el daemon responde `Error { req: None, "unsupported message" }` y la conexión sigue (`is_decode_error`).
- **`PROTOCOL_VERSION` (hoy `4`) se incrementa en todo cambio incompatible:** agregar, quitar o reordenar variantes o campos de `ClientMsg`, `DaemonMsg`, `SessionInfo`, `SpawnSpec` o `AgentSpec` cambia la codificación de `postcard`. Consecuencias de subirla:
  - La UI nueva no habla con el daemon viejo; el usuario tiene que cerrarlo (y pierde las terminales).
  - El actualizador detecta el cambio con `capyd --protocol-version` y pide confirmación antes de reiniciar ([releases.md §3](releases.md#3-auto-actualización)).
  - El [manual](manual.md) avisa del cambio en la sección de agentes.

## 3. Mensajes

**Cliente → daemon (`ClientMsg`)**

| Mensaje | Respuesta | Uso |
| --- | --- | --- |
| `Hello { version, client }` | `Welcome` | Saludo obligatorio. |
| `Spawn { req, spec }` | `Spawned { req, info }` | Nueva sesión. `argv` vacío = shell de login. |
| `Attach { req, id }` | `Attached { req, info }` | Suscribirse a una sesión existente (al restaurar). |
| `Detach { id }` | — | Dejar de recibir eventos de la sesión. |
| `Input { id, bytes }` | — | Teclas o texto pegado. |
| `Resize { id, cols, rows }` | — | Tamaño que pide el cliente. Se aplica a la PTY solo si ese cliente es el **cliente activo** de la sesión; si no, queda guardado (§4.1). |
| `Scroll { id, lines }` | — | Mover el historial. |
| `Frame { req, id, full }` | `Frame { req, id, bytes }` | Pedir las filas modificadas (o todas). Puede llegar completo aunque `full` sea `false` (§4.1). |
| `SelectStart` / `SelectUpdate` / `SelectClear` | — | Selección en el emulador (`Simple`, `Word`, `Line`). |
| `SelectionText { req, id }` | `SelectionText { req, text }` | Texto seleccionado para copiar. |
| `List { req }` | `Sessions { req, sessions }` | Sesiones vivas. |
| `Kill { id }` | `Exited` | Cerrar la sesión. |
| `Cwd { req, id }` | `Cwd { req, path }` | Carpeta actual de la shell. |
| `SetAgents { agents }` | — | Reemplaza los agentes que se detectan (desde `agents.json`). |
| `SavedSession { req, id }` | `SavedSession { req, session }` | Consulta metadatos y scrollback de recuperación para una sesión cerrada (local o remota). |
| `ClearSavedSession { id }` | — | Borra los datos de recuperación de una sesión. |
| `ClearRecovery { req }` | `ClearedRecovery { req, count }` | Borra todo el historial de recuperación guardado en el host del daemon. |

**Daemon → cliente (eventos push)**

| Evento | Significado |
| --- | --- |
| `Dirty { id }` | Hay salida nueva. Se manda a todos los suscriptores, uno por lote: hasta que algún cliente pide el frame no se manda otro (`claim_notification`). |
| `Exited { id, code }` | El proceso terminó. |
| `Title { id, title }` | Cambio de título (OSC 0/2). |
| `Bell { id }` | Campana. |
| `Agent { id, agent, state }` | Cambio de agente o de estado ([domain-model.md §3](domain-model.md#3-estado-de-un-agente)). |
| `Error { req, message }` | Error de una petición (`req`) o del protocolo (`None`). |

## 4. Frames

`capy-term::Terminal::take_frame(full)` produce un encabezado de 20 bytes (modos: cursor visible, cursor de aplicación, bracketed paste, pantalla alternativa, mouse, SGR mouse, keypad, eventos de foco) y las filas modificadas con colores y estilos (negrita, itálica, subrayado, tachado, seleccionado). Los modos incluyen dos bits más para el seguimiento del mouse: arrastre (1002) y cualquier movimiento (1003). Detrás de las filas va un bloque de enlaces: los hyperlinks OSC 8 de esas filas como rangos de celdas `[col, end)` con su URI (máximo 2 048 bytes; las más largas se omiten). Cada frame lleva como mucho 512 enlaces y 64 KB de URIs (`MAX_FRAME_LINKS`, `MAX_FRAME_LINK_BYTES`); el resto queda fuera de ese frame. Un decodificador viejo se detiene antes de ese bloque, y `frame.js` distingue un daemon viejo (sin bloque, `links: null`) de una fila sin enlaces (bloque vacío); por eso el cambio no exige subir `PROTOCOL_VERSION`. La UI reenvía esos bytes como `ArrayBuffer` al WebView y `app/src/terminal/frame.js` los decodifica. El formato es interno entre `capy-term` y `frame.js`: cambiarlo exige cambiar ambos y sus tests en el mismo commit.

`capy-term::Terminal::serialize_ansi(max_lines, max_bytes)` serializa el historial y las filas visibles a secuencias ANSI (devuelve vacío en pantalla alternativa) con tope de líneas y bytes; `capyd` lo usa para los volcados de recuperación (`MAX_RESTORE_LINES` = 2 000, `MAX_RESTORE_BYTES` = 512 KB).

### 4.1 Varios clientes en una sesión

Varios clientes pueden estar suscritos a la misma sesión (dos ventanas, el escritorio y `capy-web`, o dos equipos contra el mismo host) ([D40](architecture.md#5-decisiones-d1dn)):

- **Frames:** las filas modificadas son un solo registro dentro de `alacritty_terminal`, y el frame que las lee lo vacía. Por eso un `Frame` sale **completo** si hay más de un suscriptor o si el último frame lo leyó otro cliente. Con un solo cliente, que es el caso normal, sigue siendo incremental.
- **Tamaño (`latest`):** `capyd` recuerda el último `Resize` de cada cliente. La PTY toma el tamaño del **cliente activo**: el último que mandó `Input`, hizo `Spawn` o `Attach`. Un `Resize` de otro cliente se guarda y se aplica cuando ese cliente escribe. Si el cliente activo se va (`Detach` o desconexión), toma el control otro suscriptor con tamaño conocido. La UI vuelve a anunciar su tamaño al recuperar el foco de la terminal.
- **Scroll y selección:** son compartidos, porque hay un solo emulador por sesión, igual que el modo copia de tmux.

## 5. Detección de agentes

Cada `TICK` (1 s), solo para sesiones vivas: grupo de procesos en primer plano de la PTY → `/proc/<pgid>/comm` y los basenames de los primeros 3 argumentos (sin `.js`/`.mjs`, así `node …/gemini` se reconoce) → se compara con `AgentSpec.matches`. También cuenta cuando ese grupo es el proceso raíz de la sesión (un agente lanzado sin shell o con `sh -c` que hace `exec`): una shell nunca coincide con un agente. Agentes por defecto en `crates/capyd/src/agents.rs::default_agents()`; `agents.json` los amplía o desactiva. La lógica de estado es pura (`Tracker`) y tiene tests en el mismo archivo.

Para los agentes detectados, `crates/capyd/src/recovery.rs` busca el `conversation_id` (`/proc/<pgid>/cmdline`, `/proc/<pgid>/fd/*`, sesión reciente en disco o comando de reanudación impreso en la PTY al apagar) y lo guarda en `$XDG_STATE_HOME/capy/terminals/sessions.json`.
