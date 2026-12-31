# Modelo de dominio

Entidades, máquinas de estado e invariantes. El vocabulario está en [context.md](context.md).

## 1. Espacio de trabajo

Modelo puro en `app/src/layout/model.js` (árbol) y `app/src/layout/workspace.js` (espacios y pestañas). Toda operación devuelve un workspace nuevo; los componentes Svelte nunca mutan el árbol a mano.

```
Workspace { version: 1, spaces[], activeSpace, closedTabs[≤10] }
  └ Space { id, name, cwd, tabs[], activeTab, mru[≤20], explorer[], gitRepos[≤64], activeGitRepo, ui? }
      └ Tab { id, title, tree, focus, zoom, floating… }
          └ Node = split { id, dir: row | column, ratio ∈ [0.1, 0.9], a, b }
                 | panel { id, kind, state }
```

**Invariantes**

- Un espacio siempre tiene al menos una pestaña: si pierde la última, recibe una terminal nueva en su `cwd`.
- **Archivar un espacio** (`archiveSpace`) solo marca `archived: true`: no cierra pestañas ni terminales. La barra lateral y `cycleSpace` lo saltan, `stepSpace` reordena entre los visibles y `selectSpace` (que también usa `selectTab`) lo desarchiva al abrirlo. Si se archiva el último visible, aparece un espacio nuevo.
- Una pestaña siempre tiene al menos un panel fijo: si se vacía, desaparece. Si se cierran todos los paneles fijos, los flotantes vuelven al layout.
- `ratio` siempre está entre `MIN_RATIO` (0.1) y `MAX_RATIO` (0.9).
- **Mover un panel conserva su `id` y su `state`** (`workspace.movePanel`). Así una terminal sigue enganchada a su `sessionId` y un editor a su buffer. Nunca recrear un panel para moverlo. Los paneles solo se mueven entre espacios con el **mismo `host`** (`null` para local o el mismo destino SSH); `reopenTab` respeta la misma regla.
- Auto-tiling: `autoDir(rect)` → `row` si `w >= h`, si no `column`. Una dirección explícita lo reemplaza.
- Cerrar una pestaña la guarda en `closedTabs` (máximo 10) para `Ctrl+Shift+T`, conservando su `title` personalizado si tenía.
- **Reordenar pestañas:** el orden de `space.tabs` es el orden visual de la barra. `moveTab` mueve una pestaña a su posición final sin tocar su `id`, su árbol de paneles, `activeTab` ni `mru`: las terminales conservan su sesión y `Ctrl+1..9` sigue el nuevo orden.
- `tab.title` (`renameTab`, máximo `MAX_TAB_TITLE = 80`) es el título personalizado de una pestaña; si está definido tiene prioridad sobre el título automático del panel enfocado (conservando ` ●` en editores/notas modificados). Dejarlo vacío lo restablece a `null` (automático).
- **Estado de UI por espacio (`space.ui`):** los toggles de Archivos (`filesOpen`, `leftView`), Modo Editor (`mode`), panel de Git (`gitOpen`) y qué repositorio muestra Cambios (`gitFollow`: `"space"` o `"terminal"`, ver [§4](#4-git)) pertenecen a cada `Space` (`spaceUi`, `updateSpaceUi`, con fallback a `ui.json` para espacios antiguos); los anchos de paneles siguen siendo globales en `ui.json`.
- `sanitize()` valida el JSON restaurado: un nodo inválido se descarta en vez de romper el arranque.
- El workspace se guarda como `workspace.json` en el estado ([architecture.md §3](architecture.md#3-persistencia-y-configuración)), con debounce de 400 ms.
- **Spaces compartidos (D41, D45):** el layout de cada Space se guarda además en su máquina (`space_state_*`: el host SSH, o esta máquina para los locales), así otro equipo o navegador recupera las mismas pestañas y terminales. `workspace.json` conserva la lista de Spaces y una copia de cada uno para arrancar sin red. Se sincroniza al conectar el host, al recuperar el foco de la ventana y con cada guardado (`reconcile`, `mergeSpace` en `app/src/layout/{space-sync,workspace}.js`):
  - Cada guardado lleva la revisión en que se basó; si otro cliente guardó antes, la máquina lo rechaza y devuelve su copia. La base del merge es la última copia común (`space-sync.json`).
  - Gana la estructura de la máquina. Lo agregado en este cliente se conserva: una pestaña nueva tal cual, y un panel nuevo en una pestaña compartida, en la pestaña «Recuperados». Un panel con cambios sin guardar nunca se descarta.
  - Son de cada cliente y no cuentan como cambio: pestaña activa, orden de uso, toggles de vista y paneles flotantes.
  - Cerrar un Space deja una marca de borrado con revisión mayor (las revisiones nunca se reutilizan) y lo cierra también en los otros equipos, salvo en uno que tenga cambios sin guardar en él, que lo vuelve a escribir. Si el host no responde, el borrado queda pendiente y se envía al reconectar.

**Tipos de panel (`kind`)**: `terminal { cwd, sessionId }`, `editor { path, asText?, … }`, `diff`, `settings`, `browser { url, browser, profile, title, held? }` (D61), `question { id, context, agent, started, terminal, question, options, option?, draft?, answered? }` (D68), `board { id, terminal, started, title, text, html }` (D69), y los visores `image`, `pdf`, `csv`, `markdown`, `note`, que elige `viewerFor(path)` (`app/src/viewers/kinds.js`) según la extensión. Lo que no tiene visor va al editor. Los visores `html` y `json` son solo de vista previa: sus archivos abren en el editor y «Vista previa» elige el visor con `previewFor(path)` (`.html`/`.htm`/`.xhtml` y `.json`/`.geojson`/`.webmanifest`). Excepción: un `.json` de más de `JSON_VIEWER_BYTES` (200 KB) o minificado en una línea de más de 500 caracteres pasa del editor al visor `json` (`prefersJsonViewer`), salvo que se abra en una posición, haya una copia de buffer sin guardar o el panel tenga `asText: true` (lo marca volver al texto desde un visor, para no rebotar). El visor HTML es un `iframe` aislado ([architecture.md D46](architecture.md#5-decisiones-d1dn)).

**Panel de navegador (`browser`, D61):** la página vive en `capy_core::browser::Pool`, por `id` de panel; el componente solo la muestra.

- **Ocultar y volver:** desmontar el panel (otra pestaña, otro panel maximizado) detiene las imágenes; al volver se reengancha a la misma página. Tras `HIDDEN_LIMIT` (5 min) oculta se descarga, y al mostrarla carga su `url` de nuevo: se pierde lo escrito sin enviar. En una sesión limpia el navegador sigue abierto, con su sesión, hasta cerrar el panel. Cada apertura tiene un `viewer` propio, y ocultar con uno anterior no hace nada.
- **Cambiar de navegador o perfil** crea un panel nuevo en el mismo lugar.
- **Iniciar sesión** cierra ese navegador, abre una ventana normal sobre el mismo perfil y, al cerrarla, `browser-signed-in` hace que sus paneles sigan. Un panel que se muestra mientras tanto espera también (`signing_in`).
- **Si la página cae,** el panel ofrece volver a abrirla; los demás paneles de ese navegador siguen. Un diálogo o una petición de archivo que llega con el panel oculto se muestra al volver.
- **Zoom:** cambia el tamaño de la página y la densidad de la imagen, así el texto se vuelve a componer nítido.
- **Sincronizar (D41, D45):** el panel viaja con el layout, pero uno que este cliente ya tiene conserva su propio estado aunque la copia de la máquina traiga otro. Una sesión limpia y la copia de un espacio SSH guardan solo el sitio, y un panel que agrega el servidor queda retenido (`held`) hasta que el usuario lo carga ([security.md §3](security.md#3-contenido-no-confiable)). En `capy-web` se ve un aviso en su lugar.

**Posición de lectura (`state.view`):** cambiar de pestaña desmonta sus paneles (`{#key tab.id}` en `App.svelte`), así que cada panel guarda su vista en `state.view` al destruirse y la recupera al montarse. Viaja con el panel al moverlo y se persiste con el workspace.

- **Cuándo se escribe:** los visores, solo al destruirse, si cambió y si su primera carga terminó (si no, conservan la guardada). El editor, además, al cambiar la selección (con 2 s de espera).
- **Trampa:** Svelte quita el DOM antes de `onDestroy`, cuando un elemento ya no lee su `scrollTop`; por eso el scroll se sigue mientras ocurre (`createScrollTopTracker`, `createAnchorTracker`).
- **Qué guarda cada uno:**
  - Editor: `{ anchor, head, scrollTop }`.
  - `markdown`: un **ancla de lectura** (`app/src/viewers/scrollAnchor.js`), es decir, el primer título visible (texto normalizado + número de aparición, igual en modo local y GitHub) y el desplazamiento dentro de él, con `top`/`ratio` de respaldo. Se reaplica mientras Mermaid e imágenes cambian la altura (`ResizeObserver`, hasta `RESTORE_SETTLE_MS = 4000`) y se detiene en cuanto el usuario hace scroll. Vuelve siempre en modo local, para no llamar a la API de GitHub en cada cambio de pestaña.
  - `csv`: `{ top }`. `json`: `{ top, expanded }` (las ramas abiertas si no son las de inicio y caben en 500 rutas y 32 KiB). `pdf`: `{ page, zoom, top }` (zoom entre 0,25 y 5; 0 = ajustar al ancho).
- **Cuándo se aplica:** solo tras la primera carga correcta que el visor devuelve al `createFileTracker` de `ViewerShell`; una recarga por cambio externo conserva el scroll actual. Se usa el `scrollTop` que deja el navegador, ya recortado si el contenido se achicó. Un `state` sin `view` o con valores inválidos abre arriba.

**Restaurar una terminal:** el panel guarda `sessionId`. Al reabrir, la UI pide `Attach`; si la sesión ya no existe en `capyd`, consulta `$XDG_STATE_HOME/capy/terminals/` (`term_saved_session`): si había un agente activo (`claude`, `agy`, `codex`, `opencode`), el panel ofrece **Retomar `<agente>`** o **Nueva shell**. Retomar abre la shell de login del usuario y le escribe el comando de reanudación (`resumeCommand`, armado con el `argv` de `resumeArgv` y solo con tokens seguros): así el agente hereda el PATH que construye el perfil de la shell (nvm, pnpm…) y no el de `capyd`, y la terminal sigue viva cuando el agente termina; si era una shell normal y `terminal.restoreScrollback` está activo, restaura su salida ANSI previa al abrirla.

## 2. Buffer del editor

```mermaid
stateDiagram-v2
  [*] --> Limpio: abrir (lee mtime + hash)
  Limpio --> Modificado: editar
  Modificado --> Limpio: guardar (versión esperada OK) / descartar
  Modificado --> Conflicto: guardar y el disco cambió
  Conflicto --> Limpio: sobrescribir / recargar
  Limpio --> Hibernado: oculto > 45 s
  Hibernado --> Limpio: volver a mostrarse
  Limpio --> Limpio: cambio externo → recarga en silencio
  Modificado --> Modificado: cambio externo → aviso en la barra
```

**Cambios externos.** El watcher (`file-changed`) es el camino rápido, pero un evento se puede perder (panel desmontado, carpeta recreada, host remoto que no lo envió). Por eso cada editor y visor compara además la versión que muestra con `file_version` al montarse (un estado aparcado se verifica antes de darlo por bueno), cuando su panel recibe el foco y cuando la ventana lo recupera, con un mínimo de 300 ms entre dos del mismo panel y sin timers de sondeo. Decide la función pura `externalChangeAction` (`app/src/lib/freshness.js`):

| Situación | Resultado |
| --- | --- |
| Misma versión, archivo borrado o host inalcanzable | Nada |
| Buffer limpio | Recarga en silencio (conserva cursor y scroll) |
| Buffer modificado | Aviso «El archivo cambió en disco y tienes cambios sin guardar», salvo que el usuario ya eligiera «Mantener los míos» frente a esa versión |
| La recarga falla | Conserva lo que muestra, con «El archivo cambió en disco: estás viendo una versión anterior» y **Refrescar** |

- Una recarga automática que encuentra el buffer modificado al terminar de leer no lo pisa: muestra el aviso.
- Tras un fallo, las verificaciones por foco solo reintentan cuando cambia la versión del disco; **Refrescar** siempre reintenta.
- Nunca se apilan dos avisos ni **Refrescar** descarta cambios: si el usuario edita después de una recarga fallida, el aviso pasa a ser el de cambios sin guardar (`editorBanner`).
- Los visores usan el mismo mecanismo desde `ViewerShell` (`createFileTracker`).

**Invariantes**

- **Guardar con versión esperada:** escribir solo si `mtime + hash` no cambiaron desde que se leyó. Nunca pisar un cambio externo sin que el usuario lo elija.
- **Guardar nunca falla en silencio:** si la escritura falla, el editor muestra el motivo y el buffer sigue modificado. «Solo lectura» sale de los permisos reales del usuario sobre el archivo y su carpeta (el guardado atómico crea ahí un temporal), esté o no dentro del espacio. Un enlace simbólico se guarda en su destino y el enlace se conserva.
- **Un buffer modificado nunca hiberna** ni se descarta sin confirmación.
- Mientras está modificado se respalda en `backups/` (hot exit); el respaldo se borra al guardar o descartar.
- Límites: más de 2 MB sin resaltado; más de 20 MB solo lectura; más de 100 MB se rechaza y se ofrece `less` en una terminal.
- Abrir un archivo reutiliza un editor sin cambios de la pestaña; si no hay, abre un split.
- **Marcas de git en el margen:** la base es el contenido del archivo en el **index** (`git_diff` con `staged: false`, sin operación RPC nueva, así funciona igual por SSH). Se pide al abrir y cuando cambia el estado git de ese archivo en `gitStatus` (un refresco sin cambios no vuelve a pedirla; una respuesta vieja nunca pisa una nueva); la diferencia con el buffer se calcula en el WebView (`app/src/editor/decorations.js`, `Chunk` de `@codemirror/merge`) y se actualiza en cada edición. Archivos sin seguimiento, binarios, fuera del repo o de más de 2 MB no llevan marcas.
- **Colores de corchetes e indentación:** solo sobre las líneas visibles. La profundidad de un corchete sale del árbol de Lezer (ignora strings y comentarios); se calcula una vez por rango visible (corchetes abiertos antes del rango) y se avanza hacia adelante, así el costo no crece con la posición en el archivo. Con lenguajes legacy o texto plano se escanea el texto hasta 100 000 caracteres. El ancho de un nivel de sangría se detecta del archivo (el salto más común entre líneas, 2–8 espacios) o es `editor.tabSize` con tabs. Desactivados por encima de 2 MB, igual que el resaltado.

## 3. Estado de un agente

`Tracker` en `crates/capyd/src/agents.rs` (puro, con tests). Se evalúa cada 1 s por sesión viva. El estado sale de las reglas de pantalla del agente (`assets/agents/*.json`, `RuleSet` en `capy-agents`) y, si ninguna coincide, de la actividad, la campana y los `prompts` (`Reading::Unknown`).

```mermaid
stateDiagram-v2
  [*] --> Idle: agente detectado en primer plano
  Idle --> Working: regla Working o salida reciente
  Idle --> Waiting: regla Waiting, campana/OSC 9/777 o prompt visible
  Working --> Waiting: regla Waiting, campana/OSC 9/777 o prompt visible
  Working --> Done: dos lecturas Idle seguidas con tarea, o silencio con tarea
  Working --> Idle: dos lecturas Idle seguidas sin tarea, o silencio sin tarea
  Waiting --> Working: regla Working o salida reciente
  Waiting --> Done: dos lecturas Idle seguidas con tarea
  Waiting --> Idle: dos lecturas Idle seguidas sin tarea, o el usuario escribe
  Done --> Working: regla Working o salida reciente
  Done --> Waiting: regla Waiting, campana/OSC 9/777 o prompt visible
  Done --> Idle: el usuario escribe
```

**Reglas**

- Una regla `Working` o `Waiting` se aplica en el acto (gana a la salida reciente y a la campana); `Keep` no cambia el estado y no interrumpe dos lecturas `Idle` seguidas; cualquier otra lectura descarta la señal pendiente.
- `Idle` con regla solo termina la tarea tras dos lecturas `Idle` seguidas estando en `Working` o `Waiting`: pasa a `Done` si el usuario había escrito (`tasked`) o a `Idle` si no.
- Sin regla que coincida: campana, OSC 9/777 o un prompt visible dan `Waiting`; salida en los últimos 3 s (sin el eco de 250 ms tras una tecla) da `Working`; si deja de haber salida estando en `Working`, pasa a `Done` con tarea o a `Idle` sin ella; escribir marca `tasked` y devuelve `Done` o `Waiting` a `Idle`.
- La pantalla se vuelve a evaluar solo si hubo salida, cambió el título o cambió el agente; si no, se reutiliza la última lectura. `Tracker` solo emite `Agent` cuando el agente o el estado cambian respecto del último anunciado.
- Si el agente sale del primer plano, cambia por otro o la sesión termina, se olvida todo (`forget`): vuelve a `Idle` sin agente.
- **Explicar el estado:** `ExplainAgent` devuelve `AgentReport` (agente, estado, regla de la última lectura, `rules_version` y origen del `conversation_id`, sin texto de la pantalla); **Agentes: explicar el estado del agente** en la paleta lo copia como informe de texto.
- **Continuar en otro Space (D44):** solo entre Spaces de la misma máquina (`handoffTargets` en `app/src/agents/handoff.js`); la terminal nueva del destino recibe `resumeCommand` como `draft` (escrito, sin Enter). Un agente sin comando de reanudación no se puede continuar. Entre máquinas: la skill `capy-delegate` (D59).
- **Lanzar un agente (menú «+» de las pestañas, `app/src/agents/launch.js`):** `launchMenu` separa los agentes de `agents.json` sin `"launch": false` y con su programa instalado en la máquina en `used` (los de `ui.agentsUsed[máquina]`, el más reciente primero) y `more` (el resto, en el orden de la configuración). `ui.agentsUsed` (en `ui.json`) es `{ "": [...], "<host SSH>": [...] }`, con `""` para esta máquina (`machineKey`) y a lo sumo `MAX_USED_AGENTS` (12) nombres; `recordAgentUse` lo actualiza al lanzar un agente o al detectar uno nuevo en una terminal. Lanzar abre una pestaña con una terminal que escribe `launchCommand(agent)` (`command`, o el primer `matches`) en la shell de login, como al retomar: hereda el PATH del perfil y la shell queda al salir. «Instalado» sale de `programs_installed` (op `ProgramsInstalled` de `capy-rpc`, v10, sobre `capy_core::exec::installed`): para cada `launchProgram` (primera palabra del comando) busca con `resolve_program` en el PATH y en las carpetas de instaladores de usuario de la máquina del espacio; solo acepta nombres simples (sin `/`), como mucho `MAX_PROGRAM_QUERIES` (64). La UI lo consulta una vez por máquina y lista de agentes; si falla (un worker viejo), ofrece todos.
- La UI (`app/src/agents/agents.js`) manda una notificación de escritorio cuando un agente pasa a `waiting` o `done` y su panel no está a la vista (o la ventana no tiene foco). Máximo una cada 30 s por agente (`NOTIFY_INTERVAL_MS`).

## 4. Git

Lógica en `crates/capy-core/src/git.rs`, siempre con el CLI de `git` (D11) y `--porcelain=v2 -z`.

- Secciones `Merge`, `Staged` y `Changes` (`app/src/git/model.js`).
- **Repositorio que muestra Cambios (`shownRepo`):** con `space.ui.gitFollow = "space"`, el activo del espacio (`pickActiveRepo` sobre `space.activeGitRepo`). Con `"terminal"`, el repositorio más profundo que contiene la carpeta viva de la última terminal enfocada del espacio (`repoForDir`; la carpeta sale de `term_cwd`, así que sigue a `cd`). Enfocar un editor conserva la carpeta de la última terminal. El mismo interruptor vale para Archivos: la raíz del árbol pasa a ser esa carpeta (`explorerRoot` en `app/src/explorer/tree.js`), aunque esté fuera del espacio; mientras sigue a la terminal, las carpetas abiertas no se guardan en `space.explorer`, que conserva las del espacio para cuando se desactiva. Mientras Cambios o Archivos están abiertos y en ese modo, la UI vuelve a leer la carpeta cada 2 s (`FOLLOW_TERMINAL_POLL_MS`) solo con la ventana visible. Si la carpeta no está en ningún repositorio, vuelve al del espacio y la cabecera lo avisa (`outside`). El repositorio seguido se consulta junto a los del espacio pero **no se agrega a `space.gitRepos`**, y la carpeta seguida no se persiste. `gitFollow` es un toggle de vista de cada cliente, como `gitOpen`.
- **Múltiples repositorios y worktrees por espacio:** desde Cambios se pueden buscar repositorios en subcarpetas (`git_discover`, BFS hasta `git.scanDepth`, 3 por defecto, rango 1–8, tope 64 repos y 5000 directorios, omitiendo `.git`, `node_modules`, `target`, `.venv`, `__pycache__`) y agregarlos al espacio (`space.gitRepos`). Cada `Status` indica si es un worktree enlazado (`worktree`, vía `is_linked_worktree`). El selector del panel Git cambia el repositorio activo (`space.activeGitRepo`), permite quitar repositorios agregados y consulta `git_worktrees` (`git worktree list --porcelain`) para agrupar los worktrees vinculados indentados debajo de su repositorio padre (`groupReposWithWorktrees`), tanto los ya agregados como los disponibles para agregar con un clic. El explorador y las marcas del editor cubren todos los repositorios del espacio (`fileDecorations`, `statusForFile`), y `git_watch` vigila los metadatos `.git` (siguiendo el archivo `.git` de los worktrees) de todos ellos dentro de `MAX_WATCHED_DIRS`.
- Stage, unstage y revertir por bloque se aplican con `git apply --cached --unidiff-zero`.
- **Acciones destructivas con confirmación en rojo** (cancelable con `Esc`): descartar, borrar sin versionar (va a la papelera), revertir un bloque, borrar un stash, limpiar stashes y amend de un HEAD ya publicado (`git_head_pushed`).
- Historial de a 300 commits (`LOG_PAGE`), máximo 3000; cada commit permite iniciar una comparación directa (`base..head`) contra otro commit.
- **Comparación de referencias (`compare_files`, `compare_diff`, `compare_diff_batch`):** compara dos ramas, tags, commits o el árbol de trabajo actual (`LOCAL_REF = ":local:"`, elegible en Base o Head como «local (estado actual)») en modo merge-base (`base...head`, como un PR; con `Head = :local:` usa `merge-base(base, HEAD)` y con `Base = :local:` normaliza a comparación directa `..`) o directo (`base..head`), con detección de renombres (`-M`), estadísticas `--numstat`, inclusión de archivos sin seguimiento (`git ls-files --others --exclude-standard -z`, lectura acotada y canonizada dentro de `root`) y topes `MAX_COMPARE_FILES = 2000` y `MAX_DIFF_BATCH = 20`. Un archivo renombrado o copiado se compara blob contra blob (`base:orig` vs `head:path`) para que sus bloques sean solo las líneas cambiadas. El estado del panel Git (`createGitModel`) es por espacio y `syncCompareRoot` reinicia `base`/`head`/`pr` al cambiar de repositorio para evitar referencias inválidas entre espacios o repos. El panel Comparar se refresca con los cambios del repositorio (con espera de 400 ms) salvo que ambos lados sean hashes completos (`isPinnedCompare`). Las referencias se validan (`valid_rev`) rechazando flags, espacios, caracteres de control y `..`.
- **Información de PR (`gh_pr_info`):** autor, revisión, estado de merge, primer y último commit (sin correos) y checks de CI de `gh pr view`, normalizados a `pending`/`success`/`failure`/`skipped`/`neutral`. Comparar los muestra sobre el resumen y los refresca cada 15 s mientras haya checks en curso.
- **PRs y vista previa (`gh_prs`, `gh_pr_fetch` + `git_compare_*`):** solo con `gh`; sin `gh`, la pestaña muestra `no gh`. Clic en un PR lo abre en Comparar (`prCompareModel`: sus OIDs en modo merge-base y `compare.pr` para la cabecera, que se borra al cambiar una referencia a mano); eso y «Ver diff» muestran los cambios **sin cambiar de rama ni tocar el working tree**: `gh_pr_fetch` trae los commits base y head que falten con `git fetch --no-tags --no-write-fetch-head <remoto> pull/<N>/head <baseRefOid>` (sin refs ni `FETCH_HEAD`, también para PRs de forks; el remoto es el que apunta al repositorio del PR o, si no hay, su URL HTTPS; nunca pide credenciales y se corta a los 90 s, `PR_FETCH_TIMEOUT`) y después los archivos y diffs salen de `git_compare_*` en modo merge-base, como en Comparar (D39). Comparar muestra un resumen (`compareOverview` sobre `CompareSummary`, que incluye los últimos `MAX_COMPARE_LOG = 100` commits de `base..head`); el lateral de la vista multi-archivo usa el árbol de carpetas estilo explorador (`ChangeTree`, carpetas compactas, +/- y estado). La vista multi-archivo (`MultiDiffPanel`, `kind: "diff"` con `multi: true`) incluye ese árbol y carga progresiva por lotes de a 6 archivos al hacer scroll (`DIFF_BATCH_SIZE`); las tarjetas lejos de la vista (más de 800 px) desmontan su editor y conservan su alto.

## 5. Archivos del espacio

- Crear acepta rutas intermedias (`a/b/c.txt`). Borrar manda a la papelera (`trash`), nunca `rm`.
- El explorador lista hasta 5000 entradas por carpeta; `.git` siempre oculto. Incluye scroll horizontal cuando los nombres o la indentación superan el ancho y una barra de búsqueda de archivos por nombre sobre `index_search` (`formatSearchHits`), aplicando el mismo filtro de visibilidad (`showHidden` y `exclude`).
- **Carpetas compactas** (`explorer.compactFolders`, activado por defecto): una carpeta abierta cuyo único contenido visible es otra carpeta se une a ella en una fila (`java/com/acme`). Abrir la fila abre toda la cadena; cerrarla cierra solo la carpeta más profunda, así la fila sigue compacta. Las acciones (renombrar, nuevo archivo, terminal) actúan sobre la carpeta más profunda. Lógica pura en `flatten` (`app/src/explorer/tree.js`).
- Índice difuso: hasta 200 000 rutas, 200 resultados, respeta `.gitignore`, se invalida a los 20 s o por cambios.
- Búsqueda: hasta 5000 coincidencias (200 por archivo); omite binarios y archivos de más de 20 MB; cancelable.

## 6. Mascotas

Mascotas animadas que pasean sobre toda la ventana (D29, D34): se arrastran y se construye para ellas también sobre los sidebars y la barra de pestañas. Son decorativas, están **desactivadas por defecto** (`pets.enabled`) y no tapan lo que hay debajo: la capa tiene `pointer-events: none` salvo sobre cada sprite.

- **Tipo de mascota:** lo aporta un plugin con `contributes.pets` ([plugins.md §2](plugins.md#mascotas-contributespets)); su id es `<plugin>/<mascota>`. Validación en `app/src/pets/spec.js`. Cada animación es una lista de **variantes** elegidas al azar por `weight`. Una variante con `loop: false` se reproduce una vez y termina su estado (un bostezo); `speed` multiplica la velocidad al caminar (un trote).
- **Tamaño** (`pets.size`, 0.5–3×, se aplica al instante): `resizePets` (`app/src/pets/spec.js`) multiplica la `scale` y la `speed` de cada tipo, así una mascota más grande también camina más rápido. El mismo factor agranda los tiles (ver Tiles) y llega a `step` como `ctx.scale`: el escalón (`STEP`), el alcance del salto (`JUMP_UP`, `JUMP_REACH`) y el de la comida y los tiles de descanso crecen con él, para que una escalera de una celda siga siendo escalera.
- **Instancias:** `app/src/pets/instances.js`, guardadas en `$XDG_STATE_HOME/capy/pets.json` (`id`, `kind`, `name`, `x`, `y`, `link`), con un máximo de 20. Si el tipo de una instancia no está cargado (plugin desactivado), la instancia se conserva sin dibujarse.
- **Pisos:** el borde inferior de cada tarjeta (`.slot`, incluidas las flotantes) recortado 8 px por lado (el radio de la tarjeta), las plataformas de tiles y el piso de la ventana, que siempre va último (`floorsFrom`): el borde superior de la barra de estado (`data-pet-ground`), así nunca la tapan. Las capas de tiles y mascotas cubren toda la ventana (`.window`), con `pointer-events: none` salvo sobre cada sprite.
  - Una mascota solo usa una tarjeta en la que entra completa. En una plataforma de tiles basta con que tenga las patas (su centro, a 4 px o más del borde) sobre un tile sólido, así que se para en escalones más angostos que ella.
  - Si el layout lo achica, se corre hacia adentro; si desaparece, cae.
  - Al arrastrarla, queda limitada a la capa, así que nunca se ve cortada.
- **Máquina de estados** (`app/src/pets/behavior.js`, pura, con `rng` inyectado):

| Estado | Duración | Sigue |
| --- | --- | --- |
| `idle` | 1,5–4 s, o lo que dure una variante sin bucle | `walk` (50 %; hacia la comida o un tile de descanso si los hay), `sit` (25 %) u otra variante de `idle` |
| `walk` | 2–7 s; da la vuelta en los bordes del piso. Si va hacia comida o un tile de descanso, camina hasta él sin límite de tiempo | `idle` (70 %) o `sit`; `eat` al llegar a la comida, `curl` al llegar al tile de descanso |
| `sit` | 3–8 s | `sleep` (40 %), `idle`, o `walk` hacia un tile de descanso |
| `sleep` | 8–20 s | `sit` (50 %) o `idle` |
| `drag` | Mientras se arrastra. Se inclina como un péndulo según la velocidad horizontal (resorte amortiguado, hasta 35°), mira hacia donde va y patalea más rápido cuanto más rápido se la mueve | `fall` al soltar |
| `fall` | Gravedad hasta el piso más alto debajo. Conserva la velocidad del lanzamiento y rebota en los bordes de la ventana | `land` |
| `land` | Lo que dure su animación (aplastarse) | `idle` |
| `eat` | 2,5–4 s, con la trompa sobre la comida | `idle`; el tile de comida desaparece |
| `climb` | Lo que dure el salto (al menos 0,28 s): al subir o bajar un escalón de un tile. La mascota ya está en el piso nuevo y se dibuja desde la altura vieja con un arco (`drawY`) | `walk`, con el tiempo que le quedaba |
| `fly` | Solo mascotas con `flies`: al decidir qué hacer (salvo dormida), con 60 % de probabilidad despega. Vuela a 3 veces su velocidad por 2–5 puntos repartidos en toda la zona de paneles, ondulando 3 px arriba y abajo (`drawY`), y aterriza en un piso al azar que la sostenga. Si ese piso ya no está, cae | `land` |
| `peek` | Lo que dure su animación (una vez): al llegar a un borde con caída adelante (no el de la ventana), con 50 % de probabilidad se inclina y mira hacia abajo | `walk` en sentido contrario |
| `swim` | En la superficie del agua. Avanza al 70 % de su velocidad, dibujada 40 % de su altura más abajo con un vaivén de 1,5 px y recortada en la línea del agua, sin sombra. Con `swims`: 3–8 s y luego sigue o da la vuelta (50 %); en la orilla sale con 40 % de probabilidad. Si no hay orilla a su nivel, al terminar ese tiempo a veces (30 %) salta a un piso en alcance. Sin `swims` (cayó al agua): nada hacia la orilla más cercana sin parar y sale; si no hay orilla al nivel, salta a un piso en alcance, y si tampoco hay, nada de un lado a otro hasta que la saquen. Con movimiento reducido flota quieta | `walk` al salir (con el salto de `climb`) |
| `curl` | 10–30 s acurrucada sobre un tile de descanso; si lo borran, se levanta | `sleep` (40 %) o `idle` |
| `pet` | Al menos 2 s mientras la acarician; cada caricia lo extiende | `idle` |

- **Tiles** (`app/src/pets/world.js`, `TileLayer.svelte`):
  - Hay un solo mundo para todos los espacios: una grilla de 16 px (por `pets.size`, que agranda tiles y mascotas juntos: el mundo sigue en celdas y solo cambia su tamaño en pantalla; `scaleSpots` escala pisos y puntos, y `TileLayer` dibuja cada celda de 16 × `pets.size` px) sobre toda la ventana, guardada en `$XDG_STATE_HOME/capy/pets-world.json` (v2: `ref` con el tamaño de la ventana para el que se armó y `[col, fila, tipo]`, máximo 4000 tiles). `ref` se guarda en px de la grilla sin escalar (`worldArea`: celdas enteras que caben en la ventana × 16), no en px reales, así editar con `pets.size` mayor que 1 no mueve las construcciones.
  - **Al cambiar el tamaño de la ventana** (`project`, D34): cada **isla** (tiles que se tocan por lado o esquina, `islands`) se mueve entera y conserva su lugar relativo: si empezaba al 70 % del espacio libre (ancho de la ventana menos el de la isla) sigue al 70 %, en horizontal y en vertical, y nunca queda fuera de la ventana (una isla más ancha que la ventana se pega a la izquierda). Como las islas no se achican, al reducir la ventana se acercan: las que quedarían tocándose o superpuestas (con una celda de margen) se juntan en un grupo que se mueve entero, y se repite hasta que ningún grupo toca a otro. Así dos construcciones nunca se pisan. El pincel no pinta fuera de la ventana. El mundo guardado no cambia, así que volver al tamaño anterior lo deja igual. Una edición (trazo, estructura, mover o borrar zona) se hace sobre lo que se ve y pasa a ser el mundo guardado con el tamaño actual como `ref`; deshacer y rehacer vuelven a mundos guardados. Que una mascota coma borra la celda guardada (`baseCell`) sin reacomodar el mundo; solo si eso parte una isla y una parte se movería, se guarda lo que se ve con el tamaño actual (`eraseDrawn`), así nada salta bajo las mascotas. El mundo se vuelve a proyectar solo cuando cambia la cantidad de celdas de la ventana, y las islas se calculan una vez por mundo guardado.
  - Un `pets-world.json` v1 (sin `ref`, relativo a la zona de paneles) se migra una vez desplazando sus celdas por el origen de la zona de paneles (`migrateWorld`), así queda donde se veía. Las mascotas guardadas no se desplazan: caen desde donde estaban.
  - Los tiles son **plataformas de un solo sentido**: cada tramo horizontal de tiles sólidos sin otro sólido encima es un piso (`tileFloors`). Se camina arriba y se atraviesa desde abajo o de costado. Los decorativos (`solid: false`) no son piso.
  - Al final de una plataforma, si al lado hay otra hasta 20 px más arriba o más abajo (un tile), la mascota sigue caminando por ella: sube y baja escaleras. Si no, se asoma (`peek`) o da la vuelta. Solo se tira del borde (30 %) cuando abajo la recibe otra plataforma de tiles: los tiles no son paredes, así que tirarse hacia afuera de una estructura o contra una columna la haría atravesarla y caer fuera.
  - **Comida** (`food`): tiles decorativos con una categoría opcional (`food: "fish"`). Cada mascota tiene una dieta (`diet`): solo va a la comida de sus categorías, o a cualquiera si no tiene dieta o si la comida no tiene categoría. Cuando la mascota en `idle` o `walk` decide qué hacer, con 70 % de probabilidad va a la comida de su dieta más cercana que esté apoyada en su piso (`foodSpots`), la come (`eat`) y el tile desaparece (sale un corazón). Si otra mascota se la come antes o se borra, la deja.
  - **Agua** (`liquid`): la superficie de cada tramo de agua es un piso `liquid` (`liquidFloors`). Las mascotas con `swims` lo toman como un escalón más (se meten caminando o se tiran desde arriba); las demás no lo usan como escalón, no se tiran hacia él, no saltan ni aterrizan en él al volar, y se asoman o dan la vuelta en la orilla. Si una cae al agua, nada a la orilla y sale (`swim`).
  - **Descanso** (`rest`): almohadones, canastas y alfombras. Al decidir qué hacer en `idle`, `walk` o `sit`, si no fue a comer, con 35 % de probabilidad va al tile de descanso más cercano de su piso (`restSpots`) y se acurruca (`curl`), centrada encima. Si se borra, lo deja.
  - Desde `idle`, con 30 % de probabilidad salta a una plataforma que esté hasta 120 px más arriba y 96 px hacia el costado (`jumpTarget`). Apunta bien adentro de la plataforma (al medio si es angosta) y calcula la velocidad con la misma física de `fall` (gravedad y freno del aire), así que aterriza donde apunta.
  - Al caer, aterriza en el piso más alto que cruza mientras baja; una plataforma la atrapa aunque sus patas queden hasta 4 px fuera del borde (por el paso de cada frame) y la acomoda encima.
  - Un tile con `under` se dibuja con ese otro tile cuando tiene uno sólido encima (el pasto se vuelve tierra).
  - Se dibujan en un `<canvas>` debajo de las mascotas, que solo se redibuja cuando cambian el mundo, los tilesets o el tamaño.
- **Modo construcción** («Mascotas: construir (tiles)»):
  - Muestra la grilla, una línea verde sobre el borde de cada plataforma por donde se camina y una barra con lápiz, goma, selección, tamaño del pincel (1, 2, 3 o 5 celdas), los tiles agrupados en Plataformas (subrayado verde), Decoración (subrayado punteado) y Comida, borrar todo (pide confirmación) y salir.
  - Clic o arrastre pinta; con la goma o con clic derecho borra, con el tamaño elegido.
  - **Estructuras:** el menú «Estructuras» lista las que traen los plugins (`contributes.structures`) y las guardadas por el usuario (`$XDG_STATE_HOME/capy/pets-structures.json`, hasta 50). Al elegir una, sigue al cursor como vista previa y un clic la coloca con su centro inferior en la celda (pisa lo que haya); clic derecho suelta la herramienta. Con una zona seleccionada, «Guardar la selección como estructura» la guarda con nombre, recortada a sus tiles. Borrar una guardada pide confirmación y no cambia lo ya colocado.
  - **Deshacer:** `Ctrl+Z` (o el botón) deshace y `Ctrl+Shift+Z` / `Ctrl+Y` rehace (`history.js`, hasta 100 pasos). Cada trazo, estructura colocada, movimiento de zona, borrado de zona o «borrar todo» es un paso. El historial vive en memoria mientras capy está abierto.
  - **Selección:** arrastrar marca una zona; arrastrarla la mueve (pisa lo que haya en el destino); `Supr` la borra.
  - **Atajos** (`buildKeyAction`, `app/src/pets/keys.js`, por tecla física como D8): `B` lápiz, `E` goma, `S` selección, `T` menú de estructuras, `I` pipeta (toma el tile bajo el cursor y pasa al lápiz), `Digit1`–`Digit4` tamaño del pincel, `[` / `]` recorren la paleta y vuelven al principio (`cycleTile`). Se ignoran con Ctrl, Alt o Meta, mientras se escribe el nombre de una estructura y en medio de un trazo; con el modo activo tienen prioridad sobre la terminal o el editor enfocado, igual que `Esc` y `Supr`. `[` y `]` siguen el orden de la barra (Plataformas, Decoración, Comida).
  - **Salir:** `Esc` sale del modo construcción (y suelta la selección y la estructura); si el menú de estructuras o el campo de nombre están abiertos, primero los cierra (`escapeAction`, `app/src/pets/keys.js`). «Mascotas: borrar construcciones» vacía solo el mundo de tiles y «Mascotas: quitar todas y borrar las construcciones» quita las mascotas y vacía el mundo de tiles, ambos con confirmación; las estructuras guardadas se conservan.
  - Mientras está activo, los clics van a la grilla y no a los paneles.
- **Seguir a un agente** (menú de la mascota: «Seguir a un agente…» / «Dejar de seguir a …»): la mascota guarda la terminal (`link: { host, sessionId, panelId }`, una mascota por terminal, `linkPet`; `linkedEntry` la busca primero por panel, así el vínculo sobrevive a una terminal recuperada tras reiniciar o a una shell nueva, que cambian el `sessionId`) y toma como humor (`mood`) el estado de su agente, el mismo que capyd detecta para las notificaciones (D10, sin hooks de cada CLI). Si la terminal se cierra, el vínculo queda pero no tiene efecto.
  - `working`: se levanta si descansaba (`rouse`, que también cancela el camino a un almohadón) y camina (75 %) o se para un momento; nunca se sienta, duerme, se acurruca ni va a un almohadón. La comida sí la busca.
  - `waiting`: se levanta, salta en el lugar (40 %) o espera, y muestra un «!» sobre la cabeza. Un clic en ella lleva a la terminal del agente.
  - `done` (después de `working`): un salto y un corazón, una vez.
  - `idle` o sin agente: se comporta como siempre.
- **`capy pet …` (D35):** desde una terminal (por ejemplo, un agente) se le habla a las mascotas de la ventana abierta: `list`, `say <texto>` (globo de texto plano, hasta 140 caracteres, 4 s), `emote happy|jump|sit|sleep|wake` (`emote` en `behavior.js`), `link` y `unlink` (vincula la mascota a esa terminal; `unlink` solo suelta la que sigue a esa terminal, buscada por panel y si no por sesión). Sin `--pet <nombre o id>` usa la mascota vinculada a la terminal (`CAPY_SESSION_ID`) o la única que hay. La ventana resuelve el pedido con `handlePetRequest` (`app/src/pets/control.js`); las respuestas van en inglés porque las lee la terminal. Solo en la máquina local.
- **Clic sin arrastrar:** la mascota salta (`tap`: `fall` con velocidad hacia arriba) y sale un corazón.
- **Acariciar** («Mascotas: acariciar», `Esc` sale; apaga el modo construcción): el cursor es una mano y no se arrastra. Pasar el mouse de un lado a otro sobre una mascota (3 cambios de sentido de al menos 4 px en 700 ms, `petGesture` en `app/src/pets/petting.js`) la pone en `pet` y suelta corazones (uno cada 350 ms como máximo). No funciona mientras se la arrastra, cae, vuela, salta o nada.
- **Movimiento reducido** (`prefers-reduced-motion`): solo se sienta; no hay corazones.
- **Ritmo** (`PetLayer.svelte`):
  - Mientras alguna mascota camina, nada, cae, aterriza, se balancea o se arrastra, avanza con `requestAnimationFrame` a 30 fps como máximo.
  - Si todas descansan, solo despierta para el próximo frame del sprite o el próximo cambio de estado.
  - Con la ventana oculta no avanza.
  - Los pisos se recalculan cada 250 ms o cuando cambia el tamaño de la capa.
  - El sprite sheet se dibuja a su tamaño final (sin `transform: scale`), así un SVG queda nítido.
  - Un SVG vivo (D36) se anima solo dentro de su `<img>`: la capa no avanza sus frames, solo lo carga de nuevo cada vez que la mascota entra en un estado (`nextRun`/`liveUrl` en `spec.js`, URL con `?run=N`), así una variante que no se repite vuelve a empezar aunque sea el mismo archivo. Sus partes se mueven por pasos, como un sprite, para no repintar en cada frame. Con `prefers-reduced-motion` su CSS detiene la animación y cada parte queda en su primera pose.

## 7. Control desde la consola y por MCP

`capy ui <comando>` y `capy mcp` piden lo mismo a la ventana (D57). `assets/control/commands.json` declara cada comando; `capy_core::control` valida el pedido y `handleControl` (`app/src/control/handlers.js`, puro) devuelve la respuesta y los cambios, que `App.svelte` aplica.

- **Quién llama:** la terminal que es antepasada del proceso. Si no hay, el Space local con la carpeta más específica que contiene la actual; con empate o ninguno, se pide `--space`. Un Space archivado no se usa. `spaces`, `agents`, `commands`, `run` y `unmark` no lo necesitan. Los de la memoria valen solo desde una terminal, para su Space.
- **Lo que se abre** va a una pestaña en segundo plano, con un aviso de 8 s que lleva a ella. El foco, el Space y la pestaña activos no cambian. Quien llama reutiliza su pestaña de archivos y, aparte, su pestaña de cambios (`diff`, `compare`), salvo que el usuario la esté mirando o tenga cambios sin guardar. Las terminales siempre van en una pestaña nueva. Un Space con 50 pestañas no acepta más por esta vía.
- **Mostrar una parte (`open` con `line` y `end`):** el editor va a esas líneas y las resalta hasta que el usuario hace clic o edita (`showLines` en `decorations.js`). No es una selección: escribir no las reemplaza.
- **Terminal siempre visible (`dock`):** lleva la terminal de quien llama a un lado de su pestaña, con el tamaño pedido (40 % por defecto). Desde ahí, lo que abre aparece al lado, reemplaza lo último que mostró (salvo cambios sin guardar) y el foco de la pestaña sigue en la terminal. Con el usuario en esa pestaña, `--focus` no retiene el teclado: solo cambia el panel vecino. `off` vuelve a las pestañas; también se olvida al cerrar la terminal.
- **Notas (`note`):** capy crea un `.carpi` nuevo, `writeMarkdownNote` (`app/src/notes/markdownNote.js`) lo llena con el Markdown recibido y se abre como con `open`. Cada bloque ` ```mermaid ` queda como los diagramas del editor: una imagen con su código, que el usuario puede editar. Si un diagrama no es válido, responde cuál y por qué, y borra la nota.
- **Reporte de sesión (`report`, D56):** `app/src/agents/reports.js` (puro) guarda en memoria, por terminal local, `{ state, text, subagents }`; con `--subagent` cambia solo ese subagente (hasta 32; al llegar al tope sale el terminado más antiguo). Una tarea nueva quita los subagentes terminados y `done` los quita todos.
  - `capyd` decide el agente y su estado. Solo lo cambian `asking` y una pregunta abierta (`ask`): `shownState` muestra `waiting` donde diría `done` o `idle`, también en las notificaciones.
  - La pregunta termina cuando el agente vuelve a trabajar después de cerrar ese turno (`isTurnOver`), así que aprobar el permiso del propio `report` no la borra.
  - Se olvida si cambia o sale el agente, o se cierra la terminal; recargar la ventana también lo pierde.
- **Pregunta (`ask`, D68):** Rust escribe el contexto en `agent-questions/<id>.md` (`control::shelf`: últimos 200) y la ventana abre un panel `question`. Una por terminal: la nueva ocupa el panel de la anterior, salvo que el usuario ya haya elegido o escrito algo (`isWriting` avisa desde la primera tecla, antes de que el editor entregue el texto); entonces se rechaza. Antes de decidirlo, la ventana lee lo que se guardó desde otra; si allí se escribía algo que aún no se había guardado, ese texto pasa a la pregunta nueva; y una pregunta respondida muestra en todas las ventanas lo que recibió el agente, aunque en otra se escribiera algo distinto (`mergeAnswer`). Si otro agente ocupa ahora esa terminal, la anterior ya no se puede responder y se reemplaza. Tampoco una más antigua que vuelve al reabrir su pestaña: cuenta la última (`questionOf`).
  - Si otro cliente guardó el mismo Space, `mergeAnswer` deja la pregunta más nueva y, en la misma, cada cambio hecho desde la última copia común; una enviada sigue enviada, con el mismo resultado en todas las ventanas (`DELIVERIES`). `isWriting` e `isTooLong` son de cada ventana y no se guardan. Un panel `question` de un Space remoto no lee ni envía nada.
  - `hasOpenQuestion` (`app/src/questions/questions.js`) sale del layout, no de la memoria: el agente se muestra `waiting` donde diría `done` o `idle`, también tras reiniciar capy.
  - El editor es el de carpinote con un host propio (`answerHost.js`): sin archivo, historial ni imágenes. El borrador puede llegar cuando ya se ve otra pestaña (`takesPatch` comprueba que el panel siga con esa pregunta y que no se haya enviado ya). Es Markdown, en el estado del panel; uno de más de 20 000 bytes se conserva solo en memoria.
  - `question_answer` (`app/src-tauri/src/control.rs`) pega la respuesta entre corchetes y pulsa Enter solo si `capyd` dice, en ese momento, que la misma terminal (`started`) tiene al mismo agente en `done` o `idle`. Si la ventana no vio al agente desde que preguntó, pega sin Enter.
  - `<id>.sent`, creado de forma exclusiva, da el turno a una sola ventana. Repetir el envío es siempre un clic aparte en «Volver a enviar», nunca `Ctrl+Enter` ni un doble clic. Si el envío falla se borra; si capy murió a medias, el panel ofrece «Volver a enviar».
- **Tablero (`board`, D69):** Rust escribe `agent-boards/<id>.md` y `.html` (los mismos `control::shelf`, últimos 100) y la ventana abre un panel `board`. Uno por terminal: el nuevo ocupa el panel del anterior (`ownBoard`, que compara también cuándo empezó la terminal: `capyd` repite los números al reiniciar). Si su archivo ya se borró, el panel lo dice.
  - **Parte viva:** `boardDocument` (`app/src/boards/document.js`) une como texto, sin interpretarlo en la ventana de capy, el HTML del agente detrás del CSP, los tokens del tema, `board.css`, `runtime.js` y los componentes. `board.rs` lo carga en una vista nativa sobre el hueco que mide `followGap` (`place.js`). La vista tapa la página, así que se oculta mientras una capa de capy (`LAYERS`) toca el hueco o se arrastra algo.
  - **Vida (`LiveBoards`, `live.js`):** como mucho 3 vivos por ventana; el cuarto descarga el que lleva más tiempo sin verse, o espera un clic si los tres se ven. Uno que no se ve se descarga a los 30 s. Cada 5 s se pregunta a los que se ven si responden: si no, el panel ofrece «Esperar» y «Detener». Uno de antes de abrir capy, o cuyo proceso terminó, solo carga con un clic. Cada carga lleva un número: lo que aún diga la anterior no afecta a la nueva. Si la página se recarga (cambio de idioma), Rust termina todos.
  - **Teclado:** solo un clic del usuario le da el foco. Si la vista se oculta mientras lo tiene, pasa a su panel, nunca a una terminal. Desde dentro, los atajos de capy siguen funcionando, salvo los de editar y recorrer texto; el que usa uno le quita el teclado al tablero, que pasa a su panel. `Ctrl`+rueda cambia el zoom del panel.
  - **Componentes:** uno por archivo en `app/src/boards/components/`. La primera línea es su descripción y la segunda su ejemplo; de ahí sale lo que responde `board-components`. `capy-file` es la única acción hacia capy: abre un archivo con las reglas de `open`, como mucho una vez por segundo. `board-log` da al agente los errores de su propio tablero, o dice que no está en marcha.
- **Memoria del Space (D70):** `capy_core::space_memory` lee y escribe; la ventana solo dice de qué Space es la terminal, aunque esté archivado, y da los textos de `README.md` en su idioma (`memoryOf`, `app/src/control/memory.js`).
  - **Escribir:** con el `flock` tomado, un commit con lo que el usuario cambió por fuera (si hay), otro con lo que genera capy (`README.md`, `space.json`) si cambió, y al final el de la escritura. Cada tema, decisión, tarea y conversación tiene su archivo, así que una escritura se revierte sola; solo choca si otra posterior cambió el mismo archivo. El mismo texto no crea otro commit. El repositorio nace con la primera escritura o con «Espacio: abrir su memoria», que también pone al día `README.md` o avisa de por qué no pudo.
  - **Cambios a la vez y cortes:** cada archivo se cambia de un paso y solo si sigue como estaba (`renameat2`): lo que el usuario guarda mientras tanto recibe su commit y la escritura se repite, hasta 5 veces. `.git/capy-write.json` anota los commits pendientes y lo que dirá cada archivo: si capy muere a la mitad, la siguiente escritura quita los bloqueos de git que quedaron y termina los que siguen iguales. Un git que pasa de 15 s se detiene, y capy quita los bloqueos que dejó. Cualquier otro bloqueo es del usuario: la escritura falla y lo nombra.
  - **Temas y decisiones:** `remember` reemplaza el tema entero (60 000 bytes, 200 temas). `decide` crea `decisions/<número>.md` (título de 200 caracteres, 10 000 bytes, 2000 decisiones), con un comentario que guarda quién y cuándo. `memory decisions` da las 50 últimas y dice cuántas omite.
  - **Tareas:** hasta 500, con id `T<n>`, el nombre de su archivo. El número de una que ya no está no se vuelve a dar (`.git/capy-last-tasks`, que se anota antes de guardarla: una escritura que falla solo salta un número). Una en `doing` o `done` es de quien la tomó (`Author::is_same`: la misma conversación, o el mismo agente en la misma terminal); otro no puede tomarla ni cerrarla, pero sí volver a abrirla, porque el primero puede haberse ido. Los subagentes de una terminal cuentan como el mismo agente.
  - **Conversaciones:** `report done` guarda un archivo por conversación en `sessions/`, con sus últimos 20 resultados. El id lo da `capyd` (`terminals/sessions.json`); sin él, cada reporte es una entrada. No se guardan subagentes, reportes con `--space` ni desde fuera. Hasta 2000 conversaciones u 8 MB: sale la que lleva más tiempo sin cambios. Si no se puede guardar, `report` funciona igual y lo dice.
  - Una tarea o una conversación con JSON inválido no se toca: el comando que la usa la nombra y se niega, las listas la nombran y siguen con las demás.
- **Panel web del agente (`web-…`):** uno por terminal, con el perfil `agent.<terminal>`. `web-open` pasa por la ventana, que coloca el panel (junto a la terminal fija tiene su propio lugar: abrir un archivo no lo cierra), y Rust espera a que la página cargue. Si nadie la ve, `loadBehind` la carga sin mostrarla. Los demás comandos van directo a `Pool::act` (`crates/capy-core/src/browser/agent.rs`). `web-read` numera los elementos y cada número vale mientras dure la página. Una página que pide una ventana nueva se abre en el mismo panel. Usar una página oculta aplaza su descarga (`HIDDEN_LIMIT`).
- **Llevar al usuario (`--focus` en `open`, `diff` y `compare`):** además selecciona la pestaña. Repetirlo sobre el archivo que se está viendo solo hace scroll.
- **Cambiar de pestaña o de Space (`focus`):** Va a una pestaña por id, o por título dentro del Space, a un Space (`--space`, también SSH) o, sin argumentos, a la terminal de quien llama. Mientras `keyboardHeld`, ningún panel tiene el foco: lo libera un clic o un atajo.
- **Solo Spaces locales:** los SSH aparecen en `spaces` y `agents`, con su máquina, y se puede ir a ellos con `focus`, pero no abrir ni marcar nada.
- **Marcas** (`app/src/control/marks.js`): hasta 200, una por ruta (gana la última), con color y nota. Se ven sobre el árbol del explorador y junto a cada fila. `unmark` sin rutas quita solo las de quien llama.
- **Avance:** uno por terminal, junto a su agente en la lista. Si no se reconoce la terminal, va al único agente del Space.
- **Avisos:** uno cada 10 s por terminal; quienes llaman desde fuera comparten un solo límite. Si la ventana no tiene el foco, también es una notificación de escritorio.
- Marcas y avance viven en memoria y se van al cerrar la terminal que los puso.
