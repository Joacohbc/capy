# Notas `.capynote`

Panel nativo de tipo `note`, como los visores; no es un plugin (D21). Port del mod `rich-notes` de Herdr, con el mismo formato de archivo (D22). Lo que se copió de Herdr está listado en [third-party.md §3](third-party.md#3-código-adaptado-de-otros-proyectos).

## 1. Formato

Un `.capynote` es un zip:

| Entrada | Contenido | Compresión |
| --- | --- | --- |
| `note.md` | Markdown legible, con las imágenes como `assets/NN-nombre.ext` | deflate |
| `doc.json` | `{ version, title, blocks[] }`: la fuente de verdad al abrir | deflate |
| `meta.json` | `{ version, title, updatedAt, app: "capy" }` (Herdr ignora `app`) | deflate |
| `history.bundle` | `git bundle` con los checkpoints (opcional) | stored |
| `assets/NN-nombre.ext` | Adjuntos, numerados según su orden en el documento | stored si ya vienen comprimidos (`ALREADY_COMPRESSED`), si no deflate |

- **Bloques:** `paragraph`, `heading` (`level` 1–6), `bullet`, `numbered` y `check` (con `indent` 0–4; `check` lleva `checked`), `quote`, `codeblock`, `table` (`rows[r][c]` con runs) y `divider`.
- **Runs:** `{ type: "text", text, bold, italic, underline, strike, code, link }` o el chip `{ type: "chip", id, archivePath, assetName, caption, width, height, sizeBytes, media? }`.
- **Al abrir** se usa `doc.json`; si falta, se parsea `note.md`.
- **Los campos desconocidos de cada bloque y de `meta.json` se conservan al guardar.** Es lo que permite que el editor multimedia agregue campos (v4) sin que capy los borre.

### Versiones

| Versión | Cuándo | Quién la abre |
| --- | --- | --- |
| **v3** (`FORMAT_VERSION`, `DOC_JSON_VERSION`) | Nota con texto e imágenes | capy y Herdr |
| **v4** (`MEDIA_DOC_JSON_VERSION`) | Al menos un chip con `media: "video" | "audio"` | capy y el editor multimedia; **Herdr no** |

- Las imágenes nunca llevan `media`: una nota solo con imágenes sigue siendo v3.
- Video: `mp4`, `webm`, `mov`, `m4v`, `ogv`. Audio: `mp3`, `ogg`, `oga`, `opus`, `wav`, `m4a`, `flac`, `aac`. En `note.md` y en el prompt salen como link: `[Video: pie](assets/01-clip.mp4)`.
- capy muestra los medios («▶ Video #N», «♪ Audio #N») y edita el texto, pero no edita ni comprime medios. La reproducción depende de GStreamer del sistema.

### Compatibilidad con Herdr

- Un `.hnote` se abre igual. Guardar propone el mismo nombre con `.capynote` y no modifica el original.
- Un `.capynote` v3 renombrado a `.hnote` se abre en Herdr. El `note.md` es idéntico byte a byte al que escribe Herdr para el mismo documento (test en `app/src/notes/notes.test.js`).
- Los checkpoints de Herdr (`refs/herdr/tip`) se importan como `refs/capy/tip` (test `herdr_bundles_map_their_tip`).

### Límites

Se validan en los dos lados: `app/src/notes/doc.js` (al editar) y `crates/capy-note/src/archive.rs` (al leer y escribir). Cambiar uno exige cambiar el otro.

| Límite | Valor |
| --- | --- |
| Bloques / caracteres | 80 / 200 000 |
| Adjuntos | 20 (imagen ≤ 10 MB, audio ≤ 20 MB, video ≤ 50 MB) |
| Tabla | 25 filas × 10 columnas |
| Archivo / descomprimido | 250 MB / 300 MB |
| Rutas en el zip | Se rechazan las absolutas o con `..` |

## 2. Arquitectura

- **Rust (`crates/capy-note`):** lectura y escritura del zip (crate `zip`, solo deflate), escritura atómica (`.tmp` + `rename`), validación de límites e historial git. Sin Tauri (D23).
- **Comandos Tauri (`app/src-tauri/src/notes.rs`):** `note_create`, `note_open`, `note_draft`, `note_stage_bytes`, `note_stage_file`, `note_save`, `note_checkpoint`, `note_history`, `note_jump`, `note_close`, `note_gc`, `note_export_prompt`.
- **Binarios por IPC:** las imágenes se muestran con `file_bytes` (bytes crudos → blob URL) y las pegadas entran como cuerpo crudo en `note_stage_bytes`. **Nunca pasan como JSON ni base64.**
- **Editor (`app/src/notes`):** `contenteditable` sobre un DOM plano, un elemento por bloque con `data-type`. Dos serializadores puros y testeables (`doc.json ↔ DOM`, en `doc.js` y `dom.js`). Enter, Backspace, Tab y pegar se manejan a mano; el resto de la escritura es nativa.
- **Deshacer:** stack propio de snapshots: 200 entradas, 4 MB, agrupación de 500 ms.
- **Pegar:** un texto plano de 8 líneas o más (o más de 1200 caracteres) queda plegado como «Texto pegado #N»; sale como bloque de código en el markdown.

## 3. Staging e historial

- Cada panel tiene su carpeta `$XDG_STATE_HOME/capy/notes/<panelId>/` con `assets/`, `repo/` y `draft.json`. El token del panel solo admite `[A-Za-z0-9_-]`, hasta 64 caracteres (`stage_dir`).
- La carpeta vive mientras exista el panel: una nota sin guardar sobrevive a reiniciar la UI (hot exit, D13). Se borra al cerrar el panel; al arrancar se limpian las huérfanas (`note_gc` → `remove_orphans`).
- Una nota nueva desde la paleta nace sin archivo (`path` vacío) y el primer `Ctrl+S` abre «Guardar como» en la carpeta del espacio. Desde el explorador se crea el archivo al momento.
- **Historial:** repo git en `repo/` (CLI de `git`, D11). Checkpoint tras 700 ms sin escribir y en cada acción estructural. Máximo 80 commits (`MAX_COMMITS`); los más viejos se aplastan. `main` es la posición actual y `refs/capy/tip` la punta, para poder rehacer. Al guardar se escribe `history.bundle` (`git bundle create --all`); al abrir se restaura. Sin `git`, el historial se desactiva y el bundle se conserva intacto.

## 4. Exportar prompt

Genera `/tmp/capy-prompts/<slug>-<fecha>/prompt.md` y `assets/` con `umask 077` y rutas de imagen absolutas. Se podan las exportaciones cuando hay más de 20 o tienen más de 24 h. Acciones: copiar ruta, copiar markdown, o pegar en la terminal de un agente (pide confirmación y **no envía Enter**).

## 5. Editor multimedia (proyecto aparte)

App independiente en Rust que comparte el formato v4 mediante `capy-note`. Hará edición de imágenes (flechas, rectángulos, texto, pixelar, recortar), corte y compresión de video (H.264/AV1, audio Opus, con `ffmpeg`/`ffprobe` por CLI) y grabación de pantalla (`xdg-desktop-portal` + PipeWire, `x11grab` en X11). Falta decidir el toolkit de GUI, el nombre y el repo.
