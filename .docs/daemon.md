# Daemon `capyd` y protocolo `capy-proto`

`capyd` es el dueño único de las PTY y del estado de las terminales ([architecture.md D3](architecture.md#5-decisiones-d1dn)). Es mínimo a propósito: sin lógica de UI, para que un cambio de la interfaz no obligue a reiniciarlo ni a cerrar las terminales.

## 1. Ciclo de vida

- **Arranque:** la UI (`crates/capy-host/src/daemon.rs`) lo lanza con `setsid` si el socket no responde. Flags: `--socket <ruta>`, `--state-dir <ruta>` (`$XDG_STATE_HOME/capy/terminals` por defecto), `--scrollback <líneas>` (10 000 por defecto), `--idle-exit-secs <s>` (60 por defecto), `--help`/`-h` y `--version` (imprimen y salen sin tocar el socket), `--protocol-version` (imprime `PROTOCOL_VERSION` y sale), `--workspace-rpc-version` (imprime `WORKSPACE_RPC_VERSION` y sale), `--stdio` (puente transparente `stdin`/`stdout` ↔ `capyd.sock`, auto-lanzando el daemon con `setsid` si no corre; usado sobre SSH) y `--workspace-stdio` (worker efímero de `capy-rpc` para explorador, editor, índice y búsqueda remotos sin tocar las PTYs). La UI habla con el worker mediante `capy_rpc::client::RpcClient` (D31): conexión única bajo concurrencia, reenvío de suscripciones y aviso de cambios perdidos al reconectar, reconexión con espera exponencial (200 ms → 10 s) solo mientras haya algo suscrito, y nunca tras un error de autenticación o de versión. Los comandos `exec` que lanza el worker mueren con él (`PR_SET_PDEATHSIG`). El protocolo del worker es `Call { req, call }` → `Reply { req, reply }` tipado (D32) más suscripciones (`FsWatch`, `FileWatch`, `GitWatch`, `Poll`) y la búsqueda en streaming; cada `Call` corre en su propio hilo. `Poll` (D33) arranca muestreos en el servidor que empujan `Polled` solo cuando el resultado cambia. `WORKSPACE_RPC_VERSION` (hoy 13) sube con cualquier cambio de mensajes y también cuando un cambio de comportamiento del worker debe llegar a servidores que ya tienen `capyd`: la sonda solo reinstala si la versión no coincide.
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
- **`PROTOCOL_VERSION` (hoy `5`) se incrementa en todo cambio incompatible:** agregar, quitar o reordenar variantes o campos de `ClientMsg`, `DaemonMsg`, `SessionInfo`, `SpawnSpec` o `AgentSpec` cambia la codificación de `postcard`. Consecuencias de subirla:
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
| `SetAgents { agents }` | — | Reemplaza los agentes que se detectan, con sus `matches`, `prompts`, `rules_version` y `rules` (la UI los manda siempre, también los del catálogo; ver §5). |
| `SavedSession { req, id }` | `SavedSession { req, session }` | Consulta metadatos y scrollback de recuperación para una sesión cerrada (local o remota). |
| `ClearSavedSession { id }` | — | Borra los datos de recuperación de una sesión. |
| `ClearRecovery { req }` | `ClearedRecovery { req, count }` | Borra todo el historial de recuperación guardado en el host del daemon. |
| `ExplainAgent { req, id }` | `AgentExplained { req, report }` | Explica cómo se decidió el estado del agente de la sesión: `report` es `None` si no hay agente y si no `AgentReport { agent, state, rule, rules_version, conversation_source }`, sin texto de la pantalla. |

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

Cada `TICK` (1 s), solo para sesiones vivas: grupo de procesos en primer plano de la PTY → `/proc/<pgid>/comm` y los basenames de los primeros 3 argumentos (sin `.js`/`.mjs`, así `node …/opencode` se reconoce) → se compara con `AgentSpec.matches`. También cuenta cuando ese grupo es el proceso raíz de la sesión (un agente lanzado sin shell o con `sh -c` que hace `exec`): una shell nunca coincide con un agente. Agentes por defecto: `crates/capyd/src/agents.rs::default_agents()` arma los `AgentSpec` desde el catálogo compartido de `assets/agents/*.json` (`capy-agents`); `agents.json` los amplía o desactiva, y la UI siempre manda `SetAgents` (también con los valores por defecto y al reconectar), así que actualizar capy actualiza las reglas de un daemon en marcha. `AgentSpec` lleva `matches`, `prompts`, `rules_version` y `rules`; cada `Rule` tiene `id`, `state` (`Working`, `Waiting`, `Idle` o `Keep`), `priority`, `region` (`Title`, `Screen`, `Bottom(n)` o `AfterLastRule`) y `when` (texto, regex, `all`/`any`/`not`). `RuleSet` compila las reglas una vez por agente, descarta las inválidas y las evalúa por prioridad: gana la primera que coincide.

Cada vez que hay que leer la pantalla, `KnownAgent::read_screen` devuelve una `Reading`: `Rule(RuleState)` con el id de la regla que coincidió, o `Unknown { prompt_visible }` si ninguna coincide (comprobando si algún `AgentSpec.prompts` aparece en la pantalla). La última lectura se guarda (`last_look`) y solo se vuelve a calcular cuando hubo salida (`output_seq` cambió), cambió el título o cambió el agente; si no, se reutiliza.

`Tracker` (puro, en `crates/capyd/src/agents.rs` con tests en `agents_state_tests.rs`) convierte las lecturas en `AgentState`:

- Con `Rule(Working)` o `Rule(Waiting)`, el estado pasa a `Working` o `Waiting` en el acto; cualquier regla distinta de `Keep` descarta la señal pendiente, y `Keep` no cambia nada ni interrumpe dos lecturas `Idle` seguidas.
- Con `Rule(Idle)`, hacen falta dos lecturas `Idle` seguidas estando en `Working` o `Waiting` (escribir las reinicia): pasa a `Done` si el usuario había dado una tarea (`tasked`), o a `Idle` si no.
- Con `Unknown`: campana, OSC 9/777 o un prompt visible dan `Waiting` (gana a la salida reciente); salida en los últimos 3 s (sin contar el eco de 250 ms tras una tecla) da `Working`; si dejó de haber salida estando en `Working`, pasa a `Done` con tarea o a `Idle` sin ella; si no, conserva el estado. Escribir marca `tasked` y devuelve `Done` o `Waiting` a `Idle`.
- `Tracker::tick` solo avisa cuando el agente o el estado difieren del último anunciado; si el agente sale del primer plano o la terminal termina, se olvida (`Idle` sin agente).

`ExplainAgent` devuelve `AgentReport` con el agente, el estado, la regla de la última lectura (`None` si decidieron la actividad, la campana y los `prompts`), la `rules_version` y el origen del `conversation_id` (`Source::as_str()`: `"registry"`, `"openFile"`, `"arguments"`, `"disk"` o `"output"`; `None` si todavía se desconoce). Nunca incluye texto de la pantalla.

Para los agentes detectados, `capyd` arma un `AgentProcess` desde `/proc/<pid>` en una sola función: pid, inicio (campo 22 de `/proc/<pid>/stat`, parseado después del último `)`), argumentos de `cmdline`, archivos abiertos de `fd`, carpeta actual, `HOME` y momento en que se vio al agente por primera vez. De `/proc/<pid>/environ` lee solo el valor de la variable `config.env` de ese agente en el catálogo (`CLAUDE_CONFIG_DIR` o `CODEX_HOME`); ninguna otra variable se guarda, registra ni devuelve. La carpeta de configuración es esa variable o `home/<config.home>` del catálogo.

`crates/capy-agents/src/conversation.rs` busca el `conversation_id` en este orden por agente:

- `claude`: `<config>/sessions/<pid>.json` (su `pid` y `procStart` deben coincidir con el proceso y `sessionId` ser un UUID), argumentos (`--resume`, `-r`, `--session-id`), archivos abiertos bajo `<config>/projects/` y, por último, `<config>/projects/<claude_project_name(cwd)>/*.jsonl` en disco. El nombre de carpeta reemplaza todo lo que no sea alfanumérico ASCII por `-`.
- `codex`: archivos abiertos bajo `<config>/sessions/`, argumentos `resume <id>` y, por último, las dos carpetas de día más recientes en disco, solo con archivos cuya primera línea sea `session_meta` y `payload.cwd` coincida con la carpeta del proceso (comparando rutas canónicas cuando ambas existen).
- `agy`: argumentos (`--conversation`, `-r`), archivos abiertos bajo `.gemini/antigravity-cli/brain/<id>/` y, por último, el mapa `cache/last_conversations.json` de carpeta a id, aceptado solo si algo directamente dentro de `brain/<id>` o esa misma carpeta cambió desde que empezó el agente.
- `opencode`: solo argumentos (`--session`, `-s`).

Cada paso se ejecuta solo si los anteriores no encontraron nada. La búsqueda en disco exige un único candidato modificado desde `since_unix` (con 2 s de tolerancia); si hay varios ids distintos, también entre los archivos abiertos, o la carpeta tiene más de 2000 entradas, no se elige ninguno. En Claude, el nombre de la carpeta de proyecto no distingue `a_b` de `a b`: se descarta la conversación cuyo primer `cwd` es otro. Si la variable de configuración del agente tiene un valor que no se puede usar, solo valen sus argumentos: la carpeta predeterminada es de otras sesiones. Los registros son entrada no confiable: se leen como máximo 64 KiB del registro, 256 KiB del comienzo de una conversación y 1 MiB del mapa, solo archivos regulares (sin seguir enlaces ni esperar en un FIFO), y todo id se valida antes de usarlo.

La entrada es de un proceso concreto (pid e inicio): si el agente se vuelve a abrir, se empieza de cero. Se busca cada segundo durante los primeros 30 s sin id, después cada 5 s, y cada 10 s cuando ya lo hay (así se nota un `/clear`). Qué se conserva lo decide `decide_conversation` (puro, con tests):

- `Registry` y `OpenFile` reemplazan lo conocido; `Arguments` llena un hueco o reemplaza una deducción.
- `Disk` es una deducción: no se acepta si otra terminal viva tiene el mismo agente en la misma carpeta o ya tiene ese id, y se descarta cuando el disco deja de confirmarla. Si dos terminales deducen el mismo id a la vez, lo pierden las dos.
- El comando de reanudación impreso al apagar (`Output`) gana sobre todo.

El `conversation_id` y la carpeta de configuración no predeterminada (`config_dir`, con `#[serde(default)]` para leer archivos viejos y omitida si es `None`) se guardan en `$XDG_STATE_HOME/capy/terminals/sessions.json` y se devuelven en `SavedSessionInfo`.
