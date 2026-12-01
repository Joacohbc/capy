# Spec: `capy` — gestor de terminales + editor para Linux

> Estado: **aprobado para implementar la v1** · Fecha: 2026-11-30
> Prototipo de referencia: `~/projects/term-spike` (Tauri v2 + Svelte 5 + terminal emulada en Rust).

---

## 0. Wayfinder

| | |
|---|---|
| **Destino** | Una app de escritorio Linux independiente que reemplaza a Herdr en el uso diario: terminales persistentes con estado de agentes, layout tiling, editor estilo VSCode, git completo y paleta de comandos, con poco consumo de RAM y CPU, y extensible con plugins propios. |
| **Decisiones tomadas** | Ver §2.1 (D1–D24). |
| **Frontera activa** | Slice S0 (scaffold) → S1 (daemon + reconexión). |
| **Niebla** | Superficie exacta de la API de plugins (se define al portar los monitores), detalles del editor multimedia (§2.14), gestor de LSP, transporte remoto del daemon. **No se especifica todavía.** |
| **Fuera de alcance** | §4. |

---

## 1. Destino y criterios de aceptación

### 1.1 Problema
Herdr es cómodo pero cerrado: hay que extenderlo con mods GPUI en un sandbox con una API limitada, y depende de un producto ajeno. VSCode y Electron gastan demasiada RAM. Hace falta una base propia, rápida y liviana, que combine **multiplexor de terminales para agentes + editor + git** y se pueda extender sin límites.

### 1.2 Criterios de aceptación de la v1 (verificables)

**Rendimiento** (medidos con `bench/bench.sh` en build release, compositing desactivado):
1. Reposo, 1 espacio y 1 terminal: **≤ 250 MB de PSS total** (UI + WebKit + `capyd`). Referencia del prototipo: 231 MB.
2. Cada terminal extra vacía: **≤ +3 MB**. Una terminal con el historial lleno (10k líneas × 120 columnas): **≤ +30 MB**.
3. Editor con un archivo de 50k líneas: **≤ +60 MB**.
4. CPU en reposo (sin salida en las terminales y sin interacción): **≤ 0,5 %** de media en 30 s.
5. Velocidad de la terminal: **≥ 40 MB/s** con `yes | head -n 1000000`.
6. Latencia de tecla a pantalla: **p95 ≤ 16 ms** (medido con el marcador de eco del bench).
7. Arranque en frío hasta poder usarla: **≤ 1 s** con el daemon ya vivo, **≤ 1,5 s** sin él.

**Funcionales:**

8. Cerrar `capy` (o que se cuelgue) **no mata las terminales**. Al reabrirla vuelven los espacios, las pestañas, los splits, las terminales con su contenido, y los archivos abiertos con su scroll y selección.
9. Un editor con cambios sin guardar **sobrevive** a cerrar la app: hay backup y se restaura marcado con `*`.
10. Todos los atajos de §2.6 funcionan sin chocar con Cinnamon. Todos se pueden cambiar en `keys.json`.
11. `Ctrl+Shift+P` ofrece los 4 modos: comandos, `@` cambiar, `>` ejecutar, archivos/rutas.
12. Explorador, pestañas, git, búsqueda y paleta usan **Material Icon Theme** con el mismo mapeo que la extensión de VSCode.
13. Un tema de color de VSCode (JSON) aplicado en `settings.json` pinta la UI, el editor y la paleta ANSI de la terminal.
14. El panel de git tiene **paridad con `changes-history`** (§2.8), con confirmación en rojo antes de toda acción destructiva.
15. La lista de agentes muestra cada agente con su estado (`working` / `waiting` / `done`) y avisa con una notificación de escritorio cuando uno pasa a `waiting` y su panel no está a la vista.

---

## 2. Arquitectura

### 2.1 Decisiones (registro)

| # | Decisión | Por qué |
|---|---|---|
| D1 | **Tauri v2 + Svelte 5 + CodeMirror 6** | Validado por el prototipo: 231 MB, terminal fluida, velocidad de desarrollo web. |
| D2 | **Terminal emulada en Rust** (`alacritty_terminal`) con dibujo en canvas | Reduce el IPC ~97× frente a enviar los bytes crudos; sin parser JS; el historial vive en Rust. |
| D3 | **Daemon `capyd` separado** dueño de las PTY | Las terminales y los agentes sobreviven a la UI; se puede reiniciar la UI para liberar RAM; prepara el modo remoto. |
| D4 | La v1 es **solo local**; el protocolo del daemon ya pensado para un túnel SSH | Alcance acotado sin cerrar la puerta al remoto. |
| D5 | **Plugins de confianza** (solo propios): módulos ES con manifiesto y permisos aplicados en Rust | Rápido de construir; permite portar los mods; sin el costo de aislar cada plugin. |
| D6 | **Layout como Herdr**: Espacio → Pestaña → árbol de splits → Panel | Terminales, editores y visores son paneles iguales que se mezclan. |
| D7 | **Auto-tiling por el lado más largo** | `Alt+Enter` siempre divide bien; la dirección se puede forzar desde la paleta. |
| D8 | **Atajos: Super = sistema, Alt = paneles, Ctrl = pestañas y app** | Respeta Cinnamon (`Alt+1..5`, `Ctrl+Alt+flechas`, `Super+*`) y la shell (`Alt+letra`). |
| D9 | **Editor completo sin LSP** en la v1 | El LSP pesa cientos de MB; va en una fase siguiente. |
| D10 | **Agentes: estado + notificaciones**, detectados en el daemon | Sin acoplarse a los hooks de cada CLI. |
| D11 | **Git con paridad con `changes-history`** usando el **CLI de `git`** (`--porcelain=v2 -z`) | Respeta la config, los hooks y las credenciales del usuario; mismo comportamiento que hoy. |
| D12 | **Paleta con 4 modos**, núcleo de la navegación | Pedido explícito. |
| D13 | **Restaurar todo**, con backup de los buffers sin guardar | Igual que el *hot exit* de VSCode. |
| D14 | **Material Icon Theme** desde el paquete `material-icon-theme` (MIT) | Mismo mapeo que VSCode; los SVG se cargan bajo demanda. |
| D15 | **Temas importados de VSCode** (JSON) → variables CSS + resaltado de CM6 + ANSI | Reutiliza el ecosistema de temas. |
| D16 | **Config en JSON** dentro de `~/.config/capy/` con recarga en caliente y JSON Schema | Versionable en git, como my-herdr. |
| D17 | **Compositing de WebKit desactivado por defecto** (`WEBKIT_DISABLE_COMPOSITING_MODE=1`) | Medido: −100 MB con NVIDIA y sin pérdida para esta UI. Se puede volver a activar. |
| D18 | **Búsqueda con las librerías de ripgrep** (`grep-searcher`, `ignore`) y archivos difusos con `nucleo` | Sin depender de `rg` ni `fd` instalados; con streaming y cancelación. |
| D19 | **Una sola ventana** en la v1 | Simplifica la restauración y el estado. |
| D20 | Nombre **`capy`**, daemon **`capyd`**, logo de capibara en SVG | Elegido por el usuario. |
| D21 | **Notas como panel nativo** `note`, no como plugin | La API de plugins solo ofrece secciones de sidebar. Una nota necesita un panel, I/O binario, el portapapeles de imágenes y un teclado de editor; ampliar la API para un solo caso no compensa. |
| D22 | Extensión **`.capynote`**, el mismo zip v3 que `.hnote` | Tiene nombre propio, pero el contenido es compatible: se abren las notas de Herdr sin convertir nada. |
| D23 | El formato vive en el crate **`capy-note`** | Lo comparten capy y el editor multimedia, así el v4 se define una sola vez. |
| D24 | Video y audio en un **formato v4 común** con el editor multimedia | Una sola nota con texto, imágenes y medios; capy la muestra y el editor la edita. |
| D25 | **Interfaz en español e inglés**. El texto en español es la clave (`t("Cerrar panel")`), y `app/src/lib/locales/en.js` lo traduce. El idioma se fija al arrancar y cambiarlo recarga la ventana | No hace falta inventar claves y el código se lee como la UI. Las etiquetas definidas a nivel de módulo quedan bien sin volverlas reactivas, y las terminales sobreviven a la recarga porque viven en `capyd`. Un test exige que cada clave usada tenga su traducción. |

### 2.2 Procesos y módulos

```mermaid
flowchart LR
  subgraph UI["capy (proceso UI)"]
    WV["WebView WebKitGTK: Svelte 5 shell"]
    RC["Rust core: capy-core"]
    DC["Daemon client"]
    PH["Plugin host (permisos)"]
  end
  subgraph D["capyd (daemon headless)"]
    SM["Session manager"]
    TE["capy-term: alacritty_terminal + frame codec"]
    AG["Agent detector"]
    PTY["PTYs + child processes"]
  end
  WV -- "Tauri IPC: commands + channels + frames binarios" --> RC
  WV --> PH
  PH --> RC
  RC --> DC
  DC -- "Unix socket 0600: capy-proto" --> SM
  SM --> TE
  SM --> AG
  TE --> PTY
  AG --> PTY
```

| Crate / carpeta | Responsabilidad (módulo profundo) | Interfaz pública mínima |
|---|---|---|
| `crates/capy-term` | Emulación + codificación de las filas modificadas. Sin IO. | `Terminal::new(size, scrollback)`, `feed(&[u8])`, `resize`, `scroll(delta)`, `take_frame(full) -> Vec<u8>` |
| `crates/capy-proto` | Mensajes del protocolo del daemon y su versionado (serde + `postcard`, frames con prefijo de longitud) | `enum Request`, `enum Event`, `encode/decode`, `PROTOCOL_VERSION` |
| `crates/capyd` | Sesiones, PTY, detección de agentes, socket | binario; `capyd --socket <path>` |
| `crates/capy-core` | Servicios de la UI: `fs` (lectura y escritura con versión esperada, watch), `git`, `search`, `index`, `config`, `theme`, `icons`, `session` (persistir el layout) | un `Service` por área con 3–6 métodos |
| `app/src-tauri` | Adaptadores finos: comandos Tauri sobre `capy-core` y el daemon client | `#[tauri::command]` |
| `app/src` | Shell Svelte: `layout/`, `keymap/`, `palette/`, `panels/` (terminal, editor, diff, viewers), `sidebar/`, `plugins/`, `ui-kit/` | — |
| `plugins/` | Plugins propios (después de la v1) | `plugin.json` + `index.js` |
| `bench/` | Benchmark y capturas en Xvfb (heredado del prototipo) | `bench.sh` |

### 2.3 Protocolo del daemon (`capy-proto`)

- Socket: `$XDG_RUNTIME_DIR/capy/capyd.sock`, carpeta `0700` y socket `0600`; se verifica `SO_PEERCRED` (mismo uid).
- Handshake: `Hello { protocol_version, client }` → `Welcome { protocol_version, daemon_version }`. Si las versiones mayores no coinciden, la UI ofrece **"Reiniciar daemon"** y avisa que eso cierra las terminales.
- Requests: `Spawn { cwd, argv, env, size }`, `Attach { id }`, `Detach { id }`, `Input { id, bytes }`, `Resize { id, size }`, `Scroll { id, delta }`, `Frame { id, full }`, `List`, `Kill { id, signal }`.
- Events (push): `Dirty { id }` (agrupados, ≤ 1 cada 16 ms por sesión), `Exited { id, code }`, `Title { id, title }`, `Cwd { id, path }` (OSC 7), `Bell { id }`, `Notify { id, text }` (OSC 9/777), `Agent { id, kind, state }`.
- Los frames son **los mismos bytes** que produce `capy-term`: la UI los reenvía al WebView sin decodificarlos.
- La UI arranca `capyd` si no está corriendo (`setsid`, sin terminal de control) y se reconecta sola si el socket se cae.

```mermaid
sequenceDiagram
  participant W as WebView
  participant U as capy UI
  participant D as capyd
  U->>D: Hello v1
  D-->>U: Welcome
  U->>D: List
  D-->>U: sesiones vivas
  W->>U: restore layout.json
  U->>D: Attach id
  D-->>U: Dirty id
  U-->>W: notify channel
  W->>U: term_frame id full
  U->>D: Frame id full
  D-->>U: bytes del frame
  U-->>W: ArrayBuffer
```

### 2.4 Layout y restauración

- Modelo (TS, puro y testeable): `Space { id, name, root: path, tabs[] }` → `Tab { id, title, tree }` → `Node = Split { dir, ratio, a, b } | Panel { id, kind, state }`.
- `kind` ∈ `terminal | editor | diff | markdown | image | csv | pdf | plugin:<id>/<panel>`.
- **Auto-split:** `width >= height * 1.6` (en celdas lógicas) → derecha; si no, abajo. Las proporciones se guardan.
- **Mover paneles:** arrastrar el header de un panel fijo (más de 6 px; menos es un clic) lo suelta sobre otro panel (el borde más cercano dentro del 30% divide de ese lado, el centro intercambia), sobre una pestaña, sobre «+» (pestaña nueva) o sobre un espacio (su pestaña activa). `workspace.movePanel` es puro: el panel conserva id y estado, así la terminal sigue enganchada a su sesión. Una pestaña vacía desaparece y un espacio sin pestañas recibe una terminal nueva.
- Persistencia: `~/.local/state/capy/session.json`, escrito con debounce de 1 s y de forma atómica (tmp + rename). Las terminales guardan su `session_id` del daemon; si la sesión ya no existe, el panel ofrece "Reabrir en `<cwd>`".
- Backups de buffers sin guardar: `~/.local/state/capy/backups/<hash>.json` (máximo 50 archivos y 20 MB, se descartan los más viejos). Se borran al guardar o al descartar.

### 2.5 Paleta `Ctrl+Shift+P`

| Prefijo | Modo | Fuente |
|---|---|---|
| *(nada)* | Comandos | Registro de comandos (core + plugins) con su atajo, ordenados por uso reciente (máx. 50) |
| `@` | Cambiar | Espacios, pestañas y paneles por uso reciente, con rama y agente; chips `All / Spaces / Tabs` |
| `>` | Ejecutar | `aliases.json` (máx. 100) + últimos 10 comandos → terminal nueva en el espacio activo |
| *(ruta o nombre)* / `Ctrl+P` | Archivos | Búsqueda difusa con `nucleo` sobre el índice del espacio (máx. 200k rutas); pegar una ruta absoluta o `~`; crear archivo o carpeta |

### 2.6 Atajos por defecto (`keys.json`, todos configurables)

| Atajo | Acción |
|---|---|
| `Alt+←↓↑→` | Enfocar panel |
| `Alt+Shift+←↓↑→` | Intercambiar panel |
| `Alt+Enter` | Nueva terminal (auto-split) |
| `Alt+Shift+Enter` | Duplicar el panel actual en un split |
| `Alt+Shift+Backspace` | Cerrar panel *(`Alt+Backspace` se deja para "borrar palabra")* |
| `Alt+\` | Zoom del panel on/off |
| `Alt+=` | Modo resize (flechas; `Esc` o `Enter` para salir) |
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Shift+T` | Nueva / cerrar / reabrir pestaña |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Pestaña siguiente / anterior por uso reciente |
| `Ctrl+1..9` | Ir a la pestaña N |
| `Ctrl+Shift+N` / `Ctrl+PgUp/PgDn` | Nuevo espacio / espacio anterior o siguiente |
| `Ctrl+Shift+P` / `Ctrl+P` | Paleta / abrir archivo |
| `Ctrl+Shift+F` | Buscar en el espacio |
| `Ctrl+Shift+E` / `Ctrl+Shift+G` | Sidebar izquierdo / derecho |
| `Ctrl+S` | Guardar |

- **Contextos:** `global`, `terminal`, `editor`, `palette`. En `terminal` solo se interceptan los atajos de la lista; el resto llega a la PTY.
- **Passthrough:** el comando `Toggle key passthrough` manda todo a la terminal (para vim/tmux anidados) y se indica en la barra del panel.
- Pegar en la terminal usa *bracketed paste* y pide confirmar antes de pegar varias líneas en una shell que no lo soporta.

### 2.7 Editor y visores

- CM6 con `basicSetup`, lenguajes cargados bajo demanda (`@codemirror/language-data`), buscar/reemplazar, varios cursores, ajuste de línea, ir a la línea y modo vim opcional (`@replit/codemirror-vim`, desactivado por defecto).
- **Guardar con versión esperada:** escribe solo si `mtime + hash` no cambiaron desde que se leyó; si cambiaron → diálogo "Sobrescribir / Recargar / Comparar".
- Watch del archivo abierto: si cambia fuera y el buffer no tiene cambios → recarga en silencio; si tiene cambios → aviso en la barra.
- **Límites:** > 2 MB sin resaltado; > 20 MB solo lectura; > 100 MB se rechaza (se ofrece abrirlo con `less` en una terminal).
- **Hibernación:** un editor oculto más de 45 s y **sin cambios** destruye su `EditorView` y guarda solo `{path, selección, scroll}`. Un editor con cambios **nunca** hiberna.
- Visores: Markdown (preview/raw), imágenes y SVG, CSV/TSV (tabla virtualizada, máx. 5000 × 60 como hoy), PDF (`pdf.js` cargado bajo demanda, una página renderizada a la vez).

### 2.8 Git (paridad con `changes-history`)

Secciones `Merge`, `Staged` y `Changes` con los colores SCM de VSCode. Diff virtualizado (`@codemirror/merge`, lado a lado o en línea) con regla de resumen. Stage, unstage y revertir por archivo y por bloque (`git apply --cached`). Botón de commit dividido (inteligente / staged / commit & push / amend). Push y pull. Stash (todo con `-u`, solo tracked, `--staged`, apply, pop, drop, clear). Graph con fecha, búsqueda (`--fixed-strings -i --grep`) y filtro de rama. PRs con `gh` (búsqueda y filtro por estado; se desactiva con la insignia `no gh` si `gh` no está). "Abrir en VSCode". Insignia de cambios en el sidebar.

**Confirmación en rojo** (cancelable con `Esc`) antes de: Discard, Delete untracked, Revert block, Drop stash, Clear stashes y Amend de un HEAD ya publicado.

### 2.9 Agentes (en `capyd`)

- Cada 1 s, **solo para las sesiones vivas**: el grupo de procesos en primer plano de la PTY (`tcgetpgrp`) → `comm`/`argv` → se compara con `agents.json` (`claude`, `codex`, `agy`, `gemini`, `opencode`, `aider`; ampliable).
- Estado: `working` (hubo salida en los últimos 3 s), `waiting` (OSC 9/777, BEL, o la salida coincide con un patrón de prompt configurable por agente), `done` (el proceso del agente terminó), `idle` (sin agente).
- Notificación de escritorio (`notify-rust`) al pasar a `waiting` si el panel no está visible o la ventana no tiene foco. Máximo 1 por agente cada 30 s.

### 2.10 Plugins (forma general; el detalle está en la niebla)

- `~/.config/capy/plugins/<id>/plugin.json`: `{ id, version, main, permissions[], contributes: { commands, keybindings, sidebars, panels, settings } }`.
- Se cargan como módulos ES por un protocolo propio `capy-plugin://<id>/`. El ui-kit (Svelte + variables CSS del tema) se comparte por *import map*, así cada plugin no trae su propia copia de Svelte.
- API `capy` por plugin: `commands`, `ui.mount(slot, el)`, `exec(argv)` (sin interpolar en una shell; Rust valida contra los permisos declarados), `fs`, `terminal.open`, `storage` (con tope de KB), `events` (equivale al `shared/setShared` de Herdr), `onHidden`/`onGc`.
- Reglas heredadas de my-herdr: todas las cachés con tope, se liberan a los 30 s de quedar ocultas o ante `capy.gc`, y no hay timers mientras el plugin está oculto.
- Idioma: `capy.lang` (`"es"` o `"en"`) y `capy.t(español, inglés)` devuelve el texto del idioma de la interfaz. Cada plugin trae sus propios textos.

### 2.11 Pre-mortem (6 meses después, ¿qué salió mal?)

| # | Causa probable | Señal temprana | Mitigación incorporada |
|---|---|---|---|
| 1 | **WebKitGTK** se rompe con una actualización de Mint o un driver de NVIDIA (ventana en blanco, CPU alta) | Errores de EGL/DMABUF en el log; frames lentos | D17 (compositing desactivado); dibujo solo con canvas 2D y DOM; variables de entorno documentadas; `bench.sh` como prueba de humo después de cada actualización del sistema |
| 2 | **Se cae `capyd`** y mata todas las terminales y agentes | Panics en el log del daemon; sesiones huérfanas | Daemon mínimo (sin lógica de UI); `catch_unwind` por sesión; el panic de una sesión solo cierra esa; versionado del protocolo; el daemon no se reinicia solo al actualizar la UI |
| 3 | **La RAM crece**: historiales llenos × muchas terminales, buffers, plugins con fugas en el WebView compartido | El PSS del bench sube en cada release; `WebKitWebProcess` > 300 MB | Presupuestos (§1.2) comprobados con `bench.sh`; historial configurable (10k por defecto); hibernación de editores; plugins desmontados al ocultarse; comando `capy: Memory report` con el desglose por proceso, plugin y sesión |

**Superficie de abuso:**
- **Socket del daemon:** inyectar input en una terminal equivale a ejecutar código. Se mitiga con `0600`, carpeta `0700` en `XDG_RUNTIME_DIR` y verificación de `SO_PEERCRED`.
- **Pegado malicioso:** se mitiga con *bracketed paste* y confirmación al pegar varias líneas.
- **`exec` de plugins:** solo `argv`, nunca una cadena de shell, más una lista de permitidos por plugin.
- **Escrituras de archivos:** se mitigan con la versión esperada y la normalización de rutas (`..` y symlinks fuera del espacio se advierten).
- **Git:** las acciones destructivas siempre piden confirmación.
- **Restauración:** un `session.json` corrupto se ignora, se guarda como `.bak` y se arranca limpio.

### 2.12 Estilo visual (S14)

Referencia: el Herdr actual. Busca un aspecto curvo y minimalista, no el de VS Code. Las decisiones se tomaron el 2026-12-01.

**Principios**
- Fuentes incluidas en la app (woff2, Regular y Bold, licencias OFL en `assets/fonts/`): las 5 variantes de **Monaspace** con el parche Nerd Font (Argon, Krypton, Neon, Radon y Xenon), más **FiraCode Nerd Font Mono** como respaldo de íconos. Si el sistema ya tiene alguna instalada, se usa esa (`local()`). Solo se descargan las que se usan.
- Por defecto: la interfaz usa **MonaspiceXe** (Xenon), la terminal **MonaspiceRn** (Radon) y el editor **MonaspiceKr** (Krypton). Inter queda como respaldo de la interfaz. Los valores numéricos usan `font-variant-numeric: tabular-nums`.
- Los paneles son **tarjetas flotantes** sobre un fondo más oscuro, con un gap de 6px, radio de 8px y sin líneas divisorias.
- La paleta de la interfaz son **grises neutros (sin tinte) y un solo acento azul suave**. El tema de VS Code importado colorea solo el editor, la terminal y el resaltado de sintaxis; ya no cambia la interfaz.
- La densidad es **aireada**: filas de 28px y encabezados de sección pequeños y tenues.
- El panel con foco tiene un **borde claro tenue** de 1px, y los inactivos un borde casi invisible.
- Las animaciones son **sutiles (120ms)**: solo hover, foco y abrir o cerrar secciones. No hay animaciones en bucle ni costo de CPU en reposo, y se respeta `prefers-reduced-motion`.

**Tokens (`theme.css`, modo oscuro)**

| Token | Valor | Uso |
|---|---|---|
| `--bg-app` | `#111113` | Fondo detrás de las tarjetas y la sidebar de spaces |
| `--bg-card` | `#18181b` | Tarjetas (explorador, terminal, editor, git) |
| `--bg-raised` | `#202024` | Inputs, menús, paleta, tooltips |
| `--bg-hover` | `#ffffff0d` | Hover de filas y botones |
| `--bg-selected` | `#ffffff14` | Fila o space seleccionado, tab activa |
| `--line` | `#ffffff0f` | Borde de las tarjetas inactivas y separadores internos |
| `--line-focus` | `#ffffff38` | Borde de la tarjeta con foco |
| `--fg` | `#e4e4e7` | Texto principal |
| `--fg-muted` | `#8b8b93` | Texto secundario y encabezados de sección |
| `--fg-faint` | `#5c5c63` | Metadatos y barra de estado |
| `--accent` | `#7aa2f7` | Foco de inputs, selección activa, botón del header activo, progreso |
| `--radius-card` / `--radius-ctl` / `--radius-chip` | `8px` / `6px` / `4px` | Tarjetas / botones, tabs, inputs / chips y tags |
| `--gap` | `6px` | Separación entre tarjetas y con el borde de la ventana |
| `--row-h` | `28px` | Filas de listas (spaces, explorador, changes, plugins) |
| `--font-ui` / `--font-mono` / `--font-editor` | Xenon / Radon / Krypton | Interfaz / terminal / editor; `--font-size-ui` 13px, encabezados de sección a 11px y 600 |
| `--ease` | `120ms ease-out` | Transiciones |

`--danger`, `--warning`, `--success` y los colores de git se conservan, pero con la saturación bajada para que no compitan con el acento.

**Componentes**
- **Tabs:** la activa es una píldora (`--radius-ctl`, `--bg-selected`, borde `--line`) y las inactivas son solo texto `--fg-muted`. Llevan el ícono del programa o agente, cierran con × al hacer hover, y el botón `+` es ghost.
- **Botones del header** (Editor, Changes, Web…): ghost con ícono y texto. El activo usa `--bg-selected` y el texto en `--fg`.
- **Controles de ventana propios:** se usa `decorations: false` en Tauri, con minimizar, maximizar y cerrar dibujados a la derecha del header. La zona vacía del header sirve para arrastrar la ventana (`data-tauri-drag-region`), y el doble clic maximiza.
- **Sidebar de spaces:** fondo `--bg-app`. El space seleccionado es un bloque con `--bg-selected` y radio de 6px. Los encabezados («Spaces», «Agents», «System») van en sans de 11px, `--fg-muted`, con ▸/▾ al final.
- **Explorador:** el título va en sans 600, con la raíz a la derecha en `--fg-faint`. El buscador es redondeado (`--bg-raised`, `--radius-ctl`) con los toggles Aa, ab y .* dentro.
- **Barra de estado:** 24px de alto, sobre `--bg-app`, en sans de 11px `--fg-faint`. Muestra máquina · rama · agentes a la izquierda y la pista de comandos a la derecha.
- **Inputs, menús, paleta y tooltips:** `--bg-raised`, `--radius-ctl`, sombra suave (`0 8px 24px #0006`), y el foco con un anillo `--accent` de 1px.
- **ui-kit de plugins:** `kit.css` adopta los mismos tokens. Las barras de progreso miden 3px y tienen los extremos redondeados.

**Etapas de implementación** (cada una con capturas comparativas en `bench/results/`, sin regresión en `bench/idle.sh`)

1. **V1 Tokens y fuentes:** fuentes incluidas, la paleta neutra y desacoplar el tema de VS Code de la interfaz.
2. **V2 Tarjetas:** layout con gap, radios y borde de foco.
3. **V3 Header:** tabs en píldora, botones con ícono y controles de ventana propios.
4. **V4 Sidebar, explorador y barra de estado:** densidad, buscador redondeado y barra de estado.
5. **V5 Resto:** paleta, menús, ajustes, git y el ui-kit de plugins.

### 2.13 Notas `.capynote` (S13)

Port de `rich-notes` de my-herdr (`mods/rich-notes`). Las decisiones se tomaron el 2026-12-01; implementado el mismo día. Es un **panel nativo** de tipo `note`, como los visores; no es un plugin (D21).

**Formato `.capynote` (v3, idéntico al `.hnote` de Herdr)**

Es un zip con estas entradas:

| Entrada | Contenido | Compresión |
|---|---|---|
| `note.md` | El markdown legible, con las imágenes como `assets/NN-nombre.ext` | deflate |
| `doc.json` | `{ version: 3, title, blocks[] }`, la fuente de verdad al abrir | deflate |
| `meta.json` | `{ version: 3, title, updatedAt, app: "capy" }`. Herdr ignora `app` | deflate |
| `history.bundle` | Un `git bundle` con los checkpoints (opcional) | stored |
| `assets/NN-nombre.ext` | Las imágenes, numeradas según su orden en el documento | stored |

- **Bloques:** `paragraph`, `heading` (`level` de 1 a 6), `bullet`, `numbered` y `check` (con `indent` de 0 a 4; `check` también lleva `checked`), `quote`, `codeblock`, `table` (`rows[r][c]` con runs) y `divider`.
- **Runs:** `{ type: "text", text, bold, italic, underline, strike, code, link }` o el chip de imagen `{ type: "chip", id, archivePath, assetName, caption, width, height, sizeBytes }`.
- **Al abrir:** se usa `doc.json`; si no existe, se parsea `note.md`. Los campos desconocidos de cada bloque y de `meta.json` se conservan al guardar, para no romper el formato v4 (§2.14).
- **Compatibilidad:**
  - Un `.hnote` se abre igual. «Guardar» propone el mismo nombre con `.capynote` y no modifica el `.hnote` original.
  - Un `.capynote` renombrado a `.hnote` se abre en Herdr.
  - Los checkpoints importados de Herdr (`refs/herdr/tip`) se renombran a `refs/capy/tip`.
- **Límites** (los de Herdr, más los de video y audio del v4):
  - 80 bloques y 200 000 caracteres.
  - 20 adjuntos: imágenes de hasta 10 MB, audio de hasta 20 MB y video de hasta 50 MB.
  - Tablas de hasta 25 × 10.
  - 250 MB por archivo y 300 MB descomprimido. El zip se rechaza si tiene rutas absolutas o con `..`.

**Arquitectura**
- **Rust:** crate `capy-note`, que se comparte con el editor multimedia (D23).
  - Lee y escribe el zip con el crate `zip`, solo deflate.
  - Escribe de forma atómica: primero `.tmp` y después `rename`.
  - Valida los límites.
  - Comandos Tauri: `note_open`, `note_save`, `note_stage_asset` y `note_close`.
- **Staging:**
  - Cada panel tiene su carpeta `$XDG_STATE_HOME/capy/notes/<panelId>/`, con `assets/`, `repo/` y el borrador.
  - La carpeta vive mientras exista el panel; así una nota sin guardar sobrevive a reiniciar la UI (hot exit, D13). Se borra al cerrar el panel.
  - Al arrancar se limpian las carpetas huérfanas.
- **Imágenes por IPC:**
  - Se muestran con `file_bytes` (bytes crudos y blob URL).
  - Las pegadas entran como cuerpo crudo en `note_stage_asset`.
  - Nunca pasan como JSON ni base64.
- **Editor:**
  - Es `contenteditable` sobre un DOM plano: un elemento por bloque con `data-type`.
  - Usa dos serializadores puros y testeables: `doc.json ↔ DOM`. `doc.js` se copia de Herdr: es el modelo, el markdown y las dimensiones de las imágenes.
  - Enter, Backspace, Tab y pegar se manejan a mano; el resto de la escritura es nativa.
  - Deshacer y rehacer usan un stack propio de snapshots: 200 entradas como máximo, 4 MB y agrupación de 500 ms, igual que `transactions.js`.

**Edición (paridad con Herdr)**
- **Barra:**
  - Deshacer y rehacer, y el estado de guardado.
  - P / H1 / H2 / H3, B / I / U / S / código.
  - Viñetas / numerada / check, link y limpiar formato.
  - Imagen, tabla y divisor; Historial y Exportar prompt.
- **Atajos** (solo con el foco en la nota):
  - `Ctrl+S` guarda.
  - `Ctrl+Z` deshace; `Ctrl+Y` o `Ctrl+Shift+Z` rehacen.
  - `Ctrl+B`, `Ctrl+I`, `Ctrl+U` y `Ctrl+E` aplican negrita, itálica, subrayado y código; `Alt+Shift+5` tacha, como en Herdr. `Ctrl+K` pone un link y `Ctrl+\` limpia el formato.
  - `Ctrl+Alt+0` vuelve a párrafo y `Ctrl+Alt+1..6` pone un título.
  - `Ctrl+Shift+7`, `Ctrl+Shift+8` y `Ctrl+Shift+9` crean una lista numerada, de viñetas o de checks.
  - `Ctrl+]` y `Ctrl+[` sangran y quitan sangría; `Tab` y `Shift+Tab` hacen lo mismo en listas y en código.
- **Markdown al escribir:**
  - Al inicio de un bloque: `# `…`###### `, `- `, `* `, `1. `, `[] `, `> `, ` ``` ` y `---` cambian el tipo de bloque.
  - En línea: `**x**`, `*x*`, `~~x~~` y `` `x` `` aplican el formato.
  - Se cierran solos `(`, `[`, `{` y `"`.
- **Pegar:**
  - Una imagen del portapapeles se convierte en chip.
  - Un texto de varias líneas se parsea como markdown en bloques.
  - Con `Ctrl+Shift+V` se pega texto plano.
- **Imágenes:**
  - Se insertan pegando, arrastrando desde el explorador o el sistema, o con el botón (diálogo de archivos).
  - Tienen un pie editable.
  - Un clic las abre en el visor de imagen.
- **Tablas:** se agregan y quitan filas y columnas desde un menú en la celda.
- **Nueva nota:** no tiene atajo. Desde el explorador se crea el archivo donde se pide, igual que «Nuevo archivo». Desde la paleta la nota nace sin archivo (`path` vacío): solo existe en su staging y en `draft.json`, y el primer guardado abre el diálogo «Guardar como» en la carpeta del space.
  - Primero pide el nombre (`sin-titulo.capynote`). El archivo se crea en disco al momento, así que guardar nunca abre un diálogo.
- **Notas recientes:** no entran en la v1. Si se agregan después, no son retroactivas: empiezan vacías.

**Historial git persistente**
- Hay un repo git en `repo/` del staging; se usa el CLI de `git`, como en D11.
- Se hace un checkpoint después de 700 ms sin escribir y en cada acción estructural (bloque, imagen, tabla o pegar).
- Se guardan 80 commits como máximo; los más viejos se aplastan.
- Refs: `main` es la posición actual y `refs/capy/tip` es la punta, para poder rehacer.
- Botón **Historial:** muestra la lista de checkpoints (hora y mensaje) y permite saltar a uno. Desde ahí se puede deshacer y rehacer entre sesiones. El deshacer fino de la sesión sigue siendo el stack en memoria.
- Al guardar se escribe `history.bundle` con `git bundle create --all`. Al abrir se restaura desde el bundle. Si `git` no está instalado, el historial se desactiva y el bundle se conserva intacto.

**Exportar prompt**
- Genera `/tmp/capy-prompts/<slug>-<fecha>/prompt.md` y `assets/`, con `umask 077`, las rutas de imagen absolutas y una poda de más de 20 carpetas o más de 24 h.
- Acciones:
  - **Copiar ruta**.
  - **Copiar markdown**.
  - **Enviar a agente:** pega el markdown en la terminal con agente que tenga el foco, o en la que elija el usuario. Pide confirmación, porque un Enter enviaría el prompt.

**Criterios de aceptación (S13)**
1. `prueba.hnote` abre con sus 13 viñetas, sus 7 imágenes en su lugar y la misma negrita.
2. Guardar como `.capynote` y volver a abrir da el mismo `doc.json`: mismos ids, mismo orden y mismos assets. El `note.md` es idéntico byte a byte al que produce Herdr para el mismo documento.
3. Herdr abre el `.capynote` renombrado.
4. Cerrar la UI con una nota sin guardar y volver a abrirla recupera el contenido y el historial.
5. Saltar a un checkpoint de una sesión anterior restaura el texto y las imágenes.
6. Con la nota de 7 imágenes abierta, la UI sube como máximo 40 MB y no hay regresión en `bench/idle.sh`.

### 2.14 Editor multimedia (proyecto aparte, formato v4 compartido)

Es una app independiente **en Rust**, liviana. Toma lo de la nota y suma medios. Está en la niebla salvo lo que sigue.

- **Qué hace:**
  - Notas como `.capynote`, más bloques de **video** y **audio**.
  - **Editor de imágenes estilo Flameshot:** flechas, rectángulos, texto, marcador numerado, pixelar o desenfocar y recortar.
  - **Video:** cortar (inicio y fin, y tramos) y achicarlo (resolución o calidad).
  - **Grabar la pantalla rápido:** región, ventana o pantalla, con o sin micrófono; el video se inserta en la nota.
- **Compresión al importar:**
  - Video a H.264 o AV1 con CRF y una resolución máxima configurables.
  - Audio a Opus.
  - Siempre se muestra el tamaño antes y después. Se puede guardar el original sin comprimir.
- **Herramientas externas** (el mismo criterio que D11): `ffmpeg` y `ffprobe` por CLI para codificar, cortar y sacar miniaturas. La captura usa `xdg-desktop-portal` ScreenCast + PipeWire, con `x11grab` como respaldo en X11 (Mint/Cinnamon).
- **Formato v4** (implementado en capy):
  - Es la misma extensión `.capynote`, con `version: 4` en `meta.json` y `doc.json`.
  - El chip sigue siendo `{ type: "chip", … }` y suma `media: "video" | "audio"`. Las imágenes no llevan `media`, así una nota solo con imágenes sigue siendo v3 y Herdr la abre. El editor multimedia podrá sumar `durationMs` y `poster`.
  - Formatos: video `mp4`, `webm`, `mov`, `m4v`, `ogv`; audio `mp3`, `ogg`, `oga`, `opus`, `wav`, `m4a`, `flac`, `aac`.
  - Los medios van en `assets/` como *stored*, porque ya vienen comprimidos.
  - En `note.md` y en el prompt se escriben como link: `[Video: pie](assets/01-clip.mp4)`.
- **capy y el v4:** capy abre v4 y edita el texto. Los chips dicen «▶ Video #N» y «♪ Audio #N». Al pasar el mouse el video se reproduce mudo, y con doble clic o «Reproducir» se abre un reproductor dentro de la nota. No se editan ni se comprimen. Reproducir depende de los plugins de GStreamer del sistema. El editor multimedia abre v3 sin conversión.
- **Por definir:** el toolkit de GUI (egui, iced, o Tauri reutilizando el editor de notas), el nombre y el repo.

---

### 2.15 Releases y auto-actualización

- **`capy --focus` / `--resume`:** la primera ventana escucha en `ui.sock` (junto a `capyd.sock`). `--focus` se conecta, pide traer la ventana al frente y sale; si nadie responde, abre una ventana normal (un socket huérfano se reemplaza). En X11 el foco se pide al gestor de ventanas con `_NET_ACTIVE_WINDOW` (como `wmctrl`), porque Cinnamon/GNOME/KDE ignoran el pedido de foco de una app en segundo plano; en Wayland queda el pedido normal.
- **Ícono de la app** (`ui.appIcon`): Onsen (por defecto), Asoma o Yuzu; SVG en `assets/app-icons/`, PNG 32/128/256/512 en `app/src-tauri/icons/app/` (generados con `rsvg-convert`). `app_icon_apply` cambia el ícono de la ventana y reescribe `~/.local/share/icons/hicolor/*/apps/capy.*` solo si `install.sh` los puso ahí, refrescando la caché de íconos. El logo dentro de la interfaz sigue siendo la cabeza sola, que se lee mejor a 18 px.

- **Releases:** solo al empujar un tag `vX.Y.Z` (`release.yml`): build + tests y release con `capy`, `capyd`, íconos y `sha256`. Los push a `main` y los PR solo corren CI.
- **Quién se actualiza:** solo binarios compilados por CI (`CAPY_RELEASE` en tiempo de compilación). Un `cargo build` local nunca reemplaza su propio binario.
- **Flujo:** al abrir (15 s) y cada 6 h, `update_check` consulta el último release (API de GitHub vía `curl`). En modo `auto` (por defecto) `update_install` descarga, verifica el `sha256`, extrae y reemplaza `capy` y `capyd` por rename en su carpeta (si no se puede escribir, pide usar `install.sh`). El proceso en marcha sigue con el archivo viejo; la barra de estado ofrece «Reiniciar para vX».
- **Reinicio:** guarda el workspace, lanza el binario nuevo (ruta recordada al arrancar, porque `/proc/self/exe` apunta al archivo reemplazado) y cierra la ventana. Las terminales viven en `capyd` y sobreviven. Con archivos sin guardar, pide guardarlos primero.
- **Protocolo:** antes de instalar se pregunta al `capyd` nuevo `--protocol-version`. Si difiere del actual, el reinicio pide confirmación y detiene `capyd` (cierra las terminales), porque el viejo rechazaría a la UI nueva. Si no responde (releases anteriores al flag), se asume el mismo.
- **Ajuste:** `updates.mode`: `null`/auto, `"notify"` (solo avisa; un clic instala), `"off"`. Comando de paleta para buscar a mano.

## 3. Pruebas y seams

| Seam | Cómo se verifica |
|---|---|
| `capy-term::Terminal` | Tests en Rust: alimentar bytes ANSI → comparar los frames con *golden* (colores, wide chars, filas modificadas, resize, scroll) |
| `capy-proto` | Ida y vuelta de encode/decode; un mensaje de versión desconocida → error tipado |
| `capyd` | Integración: daemon en un `XDG_RUNTIME_DIR` temporal → `Spawn printf` → `Attach` → frame esperado; matar al cliente → reconectar → mismo contenido |
| Layout (TS puro) | Vitest: split automático, cerrar (colapsa el padre), intercambiar, mover a otra pestaña, zoom, serializar y deserializar |
| Keymap | Vitest: tecla + contexto → comando; passthrough; conflictos detectados al cargar `keys.json` |
| `capy-core::git` | Repos temporales: status, stage por bloque, stash, amend con detección de HEAD publicado |
| `capy-core::fs` | Conflicto de versión esperada; escritura atómica; watch |
| `capy-core::search/index` | Árboles temporales con `.gitignore`; tope de resultados; cancelación |
| Rendimiento | `bench/bench.sh` (Xvfb en el devcontainer) → los criterios 1–7 son **puertas** antes de cada release |
| Visual | Captura en Xvfb por slice (como `smoke.png` del prototipo) |

Desarrollo y CI: todo se compila y testea **dentro del devcontainer** (no se instala nada en el host).

---

## 4. Fuera de alcance (v1)

LSP · SSH/remoto · aislamiento de plugins de terceros y marketplace · `gemini-chat` · `web-launcher` · UI de ajustes · varias ventanas · Windows/macOS · imágenes dentro de la terminal (kitty/sixel) · ligaduras · minimapa · depurador.

---

## 5. Slices tracer-bullet

Cada slice termina **ejecutable, con tests, bench y captura**. El orden respeta las dependencias.

| Slice | Entrega (de punta a punta) | Depende de | Criterios |
|---|---|---|---|
| **S0** Scaffold | Workspace cargo + pnpm, devcontainer, logo SVG de capibara, `bench.sh` portado, compositing desactivado por defecto, ventana vacía con tema base | — | build release OK; bench en reposo ≤ 200 MB |
| **S1** Daemon + reconexión | `capy-term` + `capy-proto` + `capyd`; 1 terminal de punta a punta por socket; cerrar y reabrir la UI recupera la misma terminal con su contenido | S0 | 1, 2, 4, 5, 6, 8 (terminales) |
| **S2** Layout tiling | Espacios, pestañas, árbol de splits, auto-split, atajos `Alt`/`Ctrl` de §2.6, zoom, modo resize, restauración del layout | S1 | 8 (layout), 10 |
| **S3** Paleta | Registro de comandos y keymap visibles; modos comandos, `@` y `>` con aliases | S2 | 11 (3 de 4 modos) |
| **S4** Explorador + iconos + tema | Sidebar de archivos (lazy, watch, menú contextual), Material Icons, importador de temas de VSCode | S2 | 12, 13 |
| **S5** Editor | Panel CM6, guardar con versión esperada, cambios sin guardar, hot exit, hibernación; `Ctrl+P` difuso + modo archivos/rutas de la paleta | S3, S4 | 3, 7, 9, 11 (completo) |
| **S6** Búsqueda | `Ctrl+Shift+F` con las librerías de ripgrep, streaming, toggles `Aa`, `ab`, `.*`, include/exclude | S5 | resultados con tope y cancelables |
| **S7** Git I | Status, diff, stage/unstage/revert por archivo y bloque, commit dividido, push/pull, insignia | S5 | 14 (parcial) |
| **S8** Git II | Stash, graph con búsqueda y rama, PRs con `gh`, "Abrir en VSCode", amend con confirmación | S7 | 14 (completo) |
| **S9** Agentes | Detección en `capyd`, sidebar de agentes, estado en el encabezado del panel, notificaciones | S2 | 15 |
| **S10** Visores | Markdown, imagen/SVG, CSV/TSV, PDF | S5 | límites de RAM respetados |
| — | **v1 = S0–S10** | | Los 15 criterios en verde |
| S11 | Plugin host + API + ui-kit; port de **system, ports y docker monitor** | v1 | Se define la API (sale de la niebla) |
| S12 | Plugin **ai-usage** | S11 | — |
| S13 | **Notas `.capynote`** (§2.13): panel `note`, crate `capy-note`, paridad de edición, historial git y exportar prompt | S11 | Criterios 1–6 de §2.13 |
| S14 | **Estilo visual** estilo Herdr (§2.12), etapas V1–V5 | S12 | Capturas comparables con Herdr; CPU en reposo sin regresión |
| Aparte | **Editor multimedia** en Rust (§2.14), formato v4 | S13 | Por definir |
| Después | LSP · SSH remoto · gemini-chat · web-launcher · UI de ajustes | — | — |

---

## 6. Decisiones menores abiertas (se resuelven en su slice)

- Historial por defecto: 10k líneas, o 5k para terminales que no corren un agente (S1).
- Proporción del auto-split, `1.6`, se ajusta usándola (S2).
- Si el modo vim viene activado o desactivado por defecto (S5).
- Si el sidebar de git va a la derecha por defecto (como Herdr) o a la izquierda (como VSCode) (S7).
