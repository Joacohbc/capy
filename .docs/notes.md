# Notas `.carpi`

Panel nativo de tipo `note`, como los visores; no es un plugin (D21).

## 1. Formato

`.carpi` es la extensión de las notas nuevas; las `.capynote` guardadas antes se abren igual y conservan su nombre (D54). El contenido es el mismo zip:

| Entrada | Contenido | Compresión |
| --- | --- | --- |
| `note.md` | Markdown legible, con las imágenes como `assets/NN-nombre.ext` | deflate |
| `doc.json` | `{ version, title, blocks[] }`: la fuente de verdad al abrir | deflate |
| `meta.json` | `{ version, title, updatedAt, app: "capy" }` | deflate |
| `history.bundle` | `git bundle` con los checkpoints (opcional) | stored |
| `assets/NN-nombre.ext` | Adjuntos, numerados según su orden en el documento | stored si ya vienen comprimidos (`ALREADY_COMPRESSED`), si no deflate |

- **Bloques:** `paragraph`, `heading` (`level` 1–6), `bullet`, `numbered` y `check` (con `indent` 0–4; `check` lleva `checked`), `quote`, `codeblock`, `table` (`rows[r][c]` con runs; opcionalmente `colWidths`, un arreglo de anchos en px o `null` para automático, y `cellWrap`, `"wrap"` o `"truncate"`) y `divider`.
- **Runs:** `{ type: "text", text, bold, italic, underline, strike, code, link }` o el chip `{ type: "chip", id, archivePath, assetName, caption, width, height, sizeBytes, media?, files? }`.
- **Al abrir** se usa `doc.json`; si falta, se parsea `note.md`.
- **Los campos desconocidos de cada bloque, de cada chip y de `meta.json` se conservan al guardar.** Es lo que permite que el editor multimedia agregue campos (v4) sin que capy los borre.

### Versiones

| Versión | Cuándo | Quién la abre |
| --- | --- | --- |
| **v3** (`FORMAT_VERSION`) | Nota con texto e imágenes | capy |
| **v4** (`MEDIA_DOC_VERSION`) | Al menos un chip con `media: "video" | "audio"` | capy y el editor multimedia |

- Las imágenes nunca llevan `media`: una nota solo con imágenes sigue siendo v3.
- Video: `mp4`, `webm`, `mov`, `m4v`, `ogv`. Audio: `mp3`, `ogg`, `oga`, `opus`, `wav`, `m4a`, `flac`, `aac`. En `note.md` y en el prompt salen como link: `[Video: pie](assets/01-clip.mp4)`.
- capy muestra los medios («▶ Video #N», «♪ Audio #N») y edita el texto, pero no edita ni comprime medios. La reproducción depende de GStreamer del sistema.

### Compatibilidad hacia adelante

- **Campos desconocidos:** bloques y chips los guardan en `extra` y los reemiten tal cual. `meta.json` conserva los suyos como slices JSON crudos (`RawValue`), sin pasar por `serde_json::Value`, con su formato y orden de claves.
- **Tablas:** `colWidths` y `cellWrap` son campos propios (no van en `extra`) y se editan en el DOM (`data-col-widths`, `data-cell-wrap`); en `note.md` la tabla sale sin ellos.
- **Archivos asociados:** un chip puede llevar `files: [{ archivePath, assetName }]` además de su adjunto principal. Capy no los muestra, previsualiza ni exporta como imágenes.
  - Al abrir se extraen a staging con el chip; al guardar viajan con el mismo prefijo `NN-`, así que se renombran juntos al reordenar la nota y se reescribe su `archivePath`.
  - Se descartan las entradas con `archivePath` repetido dentro del chip o igual al de un chip (no es un límite); dos chips duplicados pueden compartir el mismo archivo.
  - `stagedName` sale solo del staging, nunca del JSON. Un archivo que no se pudo preparar conserva su `archivePath` original y no se exporta con un nombre nuevo.

### Umbrales de aviso

No hay límites duros de contenido, salvo el tope de transferencia de las notas en un host SSH (ver [Bloqueos de seguridad](#bloqueos-de-seguridad)): las notas pueden superar estos valores y capy pide confirmación antes de abrirlas o de hacer la acción que los cruza. Los umbrales viven solo en `carpinote-core` (una sola fuente en Rust); `crates/capy-note/src/archive.rs` los reexporta y la UI los consulta a `packages/core-wasm` (`limits()` y `thresholdWarnings`).

| Umbral | Valor |
| --- | --- |
| Bloques / caracteres | 80 / 200 000 |
| Adjuntos (chips) | 20 |
| Tamaño por archivo | imagen 10 MB, audio 20 MB, video o cualquier otro archivo asociado o de extensión desconocida 50 MB |
| Tabla | 25 filas × 10 columnas |
| Archivo / descomprimido | 250 MB / 300 MB |
| Ratio de compresión | 100:1 |
| `history.bundle` | 50 MB (solo aviso; nunca recorta ni rechaza) |

- **Antes de abrir:** se inspecciona sin extraer: directorio central y escaneo en streaming de `doc.json` para contar chips (con más de 300 MB declarados no se escanea y se avisa «doc.json muy grande»). También avisa si la memoria estimada supera la mitad de la disponible.
  - En capy, `CapyHost.openFile` llama a `note_inspect(token, path, host)` (en remoto descarga y cachea el archivo una vez) y, si hay avisos, pide confirmación nativa antes de `note_open`. Al cancelar limpia la caché remota, no extrae nada y el editor muestra «Se canceló la apertura de la nota.».
  - `note_open` usa esa caché o lee el archivo local una sola vez, valida y extrae desde esos mismos bytes, y guarda la copia validada en staging (`.original.capynote`). `note_archive_bytes(token)` se la entrega al editor sin otra lectura.
  - El editor inspecciona a su vez los bytes con `core.inspect` (WASM) antes de `core.open`; una confirmación ya aceptada no se repite. `packages/editor` formatea el detalle, con «Abrir igual» y «Cancelar».
- **Mientras se edita:** `thresholdWarnings(before, after)` (WASM) indica solo los umbrales que una acción cruza (antes ≤ límite < después). El editor pide confirmación antes de tocar el DOM o el historial; si se acepta, ejecuta la acción completa, sin recortar nada.
- **Versión futura:** la versión de origen se lee de `doc.json` y `meta.json` del archivo en disco al abrir, también al restaurar un borrador, y se entrega como `sourceVersion`. Si es mayor que 4, la nota se abre en solo lectura, con un aviso: sin edición, guardado, checkpoints ni commits. Ausente vale 3; presente pero no entera no negativa (`4.5`, `"v5"`, negativa) cuenta como futura.

### Bloqueos de seguridad

Solo se niega la operación cuando está en riesgo el dispositivo o la integridad de los datos:

- **Rutas:** el zip rechaza las absolutas, con `..` o que escapan del archivo. Los nombres de assets que capy acepta (`is_archive_asset_name`: también `aux.png`, `a:b.png` u ocultos) se mapean al leer a un nombre de staging seguro (§3), y nunca se escribe el original en disco. Al escribir staging y exportaciones se exige `is_plain_name`.
- **Forma del historial:** `history.bundle` no es confiable y lo valida `carpinote-history` al importarlo. Rechaza prerrequisitos y capacidades desconocidas, verifica el trailer SHA-1 del pack y cada id de objeto, y exige en cada árbol alcanzable, y en el destino de un salto, la forma fija: raíz solo con `note.md`, `doc.json` y `meta.json` como blobs regulares (`100644` o `100755`; el bit ejecutable se ignora) y, opcionalmente, un árbol `assets` con blobs regulares de nombres aceptados. Sin symlinks, submódulos, subárboles ni `.gitattributes`/`.gitmodules`/`.gitignore`.
- **Espacio libre:** antes de extraer (`unpack`) y de escribir (`pack`, `note_stage_bytes`, `note_stage_file`, caché remota) se consulta `statvfs` y se rechaza si lo necesario más un margen fijo de `512 MiB` no entra. Un salto a un checkpoint cuenta `bytes + entradas × 4096`.
- **Inodos:** al extraer y al saltar se exige `f_favail >= entradas + max(10_000, 1 % de f_files)`; se omite cuando `f_files == 0` (inodos dinámicos).
- **Memoria libre:** se rechaza si lo necesario más un margen de `max(512 MiB, 10 % de la RAM total)` no entra en la memoria disponible (`MemAvailable` de `/proc/meminfo`, con `libc::sysinfo` como respaldo).
  - El tamaño del archivo (`metadata.len()`) se comprueba antes de leerlo en `inspect`, `unpack` y `source_version`. La apertura suma el zip completo y los tamaños declarados de sus assets, que se copian a staging en streaming y no a un `Vec`.
  - `doc.json` y `meta.json` se guardan como texto crudo en `Contents`: Rust solo extrae versión y título, y el JSON se parsea en JS.
  - La estimación sale de un escáner estructural en streaming de `carpinote-core`: `raw_json_bytes × 8 + json_values × 96 + (blocks + table_cells + chips) × 4096 + line_breaks × 512 + note.md × 4` (para `meta.json`, `raw × 8 + values × 96`):

    | Factor | Qué cubre |
    | --- | --- |
    | `8` | String de Rust, copia escapada por IPC (hasta 2×) y string de JS |
    | `96` | Parseo de JavaScriptCore: ~62 bytes por valor más el segundo modelo de `hydrate`, × 1,5 (medido: entre 24 y 31 bytes de RSS por byte crudo en los peores casos, como `[[[]],...]`) |
    | `4096` | Nodo DOM de un bloque, chip o celda (`td` + slot de cursor + cajas de layout) |
    | `512` | Cada `\n` o `\u000a` dentro de un string, que el editor convierte en un `<br>` |

  - Los borradores pasan por el mismo escáner antes de leerlos (`note_draft_read`, y `note_open` para los viejos).
  - El historial se importa con el presupuesto `available - max(512 MiB, 10 % de la RAM total) - bytes.len()` y topes duros de 20 000 objetos, 512 MiB (`MAX_HISTORY_UNCOMPRESSED_BYTES`) y 50 eslabones de delta. Los tamaños declarados se comparan con el presupuesto antes de inflar o asignar, y se rechazan los ciclos de deltas o una base inexistente; antes de leerlo se exige un archivo regular de hasta 512 MiB que entre en la memoria libre, abierto con `O_NOFOLLOW`. Un salto cuenta el repositorio en memoria y su copia antes de clonarlo y, antes de escribir staging, suma la estimación del documento y sus adjuntos. `open_note` suelta los bytes del zip antes de restaurar el historial.
  - La exportación remota suma los tamaños de los adjuntos más el markdown, rechaza si superan `MAX_RPC_BYTES` o la memoria disponible y recién entonces lee cada uno con `read_file_checked`.
- **Notas en un host SSH:** leer o guardar un archivo de más de 250 MiB (`MAX_NOTE_ARCHIVE_BYTES` en `capy-rpc`) se rechaza. Ese tope es el único control de tamaño antes de descargar: `note_inspect` y `note_open` comprueban la memoria local después, sobre los bytes recibidos; un medio remoto y la lectura de la versión del destino al guardar no la comprueban.
- **Cabeceras zip que mienten:** se cuentan los bytes reales de cada entrada y se corta si produce más que su tamaño declarado.
- **Versión más nueva:** `note_save` y `pack` leen la versión del archivo destino antes de escribir, y `note_checkpoint` la de origen guardada en staging; si es mayor que 4, rechazan. `carpinote-core` también rechaza guardar JSON con más de 128 niveles de anidamiento.

## 2. Arquitectura

- **Rust (`crates/capy-note`):** host fino sobre `carpinote-core` (zip, límites, compatibilidad, estimación de memoria, forma del historial) y `carpinote-history` (historial git en memoria sobre crates `gix-*`), por dependencia de ruta relativa temporal a `../capynote` (D51). Aporta staging, comprobaciones del dispositivo, escritura atómica (`.tmp` + `rename`) y errores en español. Sin Tauri.
- **Comandos Tauri (`app/src-tauri/src/notes.rs`):** `note_create`, `note_inspect`, `note_open`, `note_draft`, `note_draft_read`, `note_draft_asset_save`, `note_draft_asset_read`, `note_clear_staging_draft`, `note_archive_bytes`, `note_asset_bytes`, `note_media_bytes`, `note_stage_bytes`, `note_stage_file`, `note_discard_staged`, `note_discard_cached`, `note_save`, `note_checkpoint`, `note_history`, `note_jump`, `note_close`, `note_gc`, `note_export_prompt`. Son solo de escritorio (`DESKTOP_ONLY` en `crates/capy-host`, D42).
- **Binarios por IPC:** siempre bytes crudos, **nunca JSON ni base64**. `note_asset_bytes` lee adjuntos (→ blob URL), `note_media_bytes` los archivos elegidos o soltados, y `note_stage_bytes` recibe los pegados y los archivos asociados de cualquier extensión. Ninguno usa el tope `MAX_BINARY_BYTES` de los visores: `note_asset_bytes` y `note_media_bytes` local comprueban la memoria libre, `note_media_bytes` remoto solo tiene el tope de 250 MiB de §1, y `note_stage_bytes` comprueba el espacio en disco.
- **No pisar cambios ajenos:** `note_open` da la versión del archivo (un hash) y `note_save` la recibe en `expected`. Si el archivo ya dice otra cosa, no escribe y responde `conflict` (con `kept` si la otra versión quedó en el historial de la memoria); `CapyHost` pregunta, y solo reemplaza la versión que el usuario aceptó. Sin `expected` (guardar como, nota nueva) no se compara. Un borrador viejo no dice de qué versión salió: al guardarlo siempre pregunta. Un borrador recuperado de una versión anterior se compara con esa, no con la que se abrió.
- **Guardar:** el editor empaqueta el zip en WASM (`packages/core-wasm`); `CapyHost` lo abre, prepara sus adjuntos con `note_stage_bytes` y llama a `note_save` con el payload, para que Rust reempaquete y actualice el historial. Con `suggestedName` sin `path`, o sin nota guardada, pregunta el destino con el diálogo nativo y actualiza la ruta del panel.
- **`CapyHost` (`app/src/notes/capyHost.js`):** implementa `NoteHost` con `invoke`: abrir, guardar, staging, borradores (`host.drafts`), historial y las acciones «Exportar prompt» y «Pegar en la terminal de un agente». Además:
  - `bytes.openCancelled` llama a `note_discard_cached`; las confirmaciones usan el diálogo nativo si está disponible.
  - `features.history` es `true`; `features.clipboardImage` sigue el portapapeles de escritorio, y `clipboard.writeImage` copia un PNG (en el navegador, solo si permite escribir imágenes).
  - `system.openUrl` solo deja pasar `http:`, `https:` y `mailto:` a `openLink` (D53, D61); `system.exportSelection` reescribe las rutas de assets a rutas absolutas de staging; `system.defaultFilename` usa `sin-titulo`/`sin-titulo.carpi` localizados; `system.lang`/`host.lang` exponen el idioma. El editor recibe el `t()` de capy, con su propio diccionario como respaldo.
- **`CapyNotePanel.svelte`:** envoltorio fino de `NoteEditor` (`../capynote/packages/editor`) y `ViewerShell`. Pasa `onDirtyChange`, implementa `saveNow()` y `discard()` delegando en el editor, y manda los drops de Tauri y los `text/x-capy-path` del explorador a `NoteEditor.insertFiles`. Los tokens `--cn-*` se mapean a los de capy en `.capy-note` (`app/src/theme.css`).
- **En `packages/editor`:** el modelo `doc.json ↔ DOM`, los serializadores, las tablas, deshacer (snapshots propios) y pegar (textos largos plegados como «Texto pegado #N»).

## 3. Staging e historial

**Staging:** cada panel tiene `$XDG_STATE_HOME/capy/notes/<panelId>/` con `assets/`, `.original.capynote`, `history.bundle` y la caché remota.

- El token (`panelId`) solo admite `[A-Za-z0-9_-]`, hasta 128 caracteres, y no puede ser `drafts` (`validate_token`, `stage_dir`).
- Vive mientras exista el panel. Al cerrarlo se borra junto con su historial en memoria; al arrancar, `note_gc` (`remove_orphans`) limpia las carpetas huérfanas sin tocar `drafts/` ni seguir symlinks.
- **Nombres seguros e inmutables:** `load-<entrada>-<seguro>` para los adjuntos del archivo (misma regla que `safeStagedComponent` de carpinote), `hist-<short>-<seguro>` único para los de un salto y un nombre opaco de `note_stage_bytes` para los nuevos. Los assets se escriben con `0644`.
- Una nota nueva desde la paleta nace sin archivo (`path` vacío) y el primer `Ctrl+S` abre «Guardar como» en la carpeta del espacio. Desde el explorador se crea el archivo al momento.

**Borradores (hot exit, D13):** viven por documento, no por panel, en `$XDG_STATE_HOME/capy/notes/drafts/<draftToken>.json`, con sus adjuntos durables en `<draftToken>.assets/`. Carpetas `0700`, archivos regulares `0600`, escritura atómica (temporal `create_new` + `rename`) y lectura con `O_NOFOLLOW`.

- **Token:** `draft-<hash>` sobre `${host || "local"}\0${ruta}` para notas guardadas; `draft-u-<n>-<panelId>` para notas sin título, que sobrevive a reiniciar la UI porque el panel conserva su `id`.
- **Contenido:** snapshot JSON v2 (`title`, `docJson`, `meta`, `sourceVersion`, `fileVersion` si el host la dio, y adjuntos con identidad estable: del archivo por `index`/`archivePath`/nombre, del host por `key` y tamaño). Rust lo guarda tal cual.
- **Cuándo se escribe:** 700 ms después de editar, en cola ordenada por secuencia, y al ocultar, recargar o destruir (`visibilitychange`, `beforeunload`, destroy). No depende del historial. Los bytes de los adjuntos se guardan antes (`note_draft_asset_save`) que el snapshot (`note_draft`).
- **Al restaurar** (`note_draft_read`): `resolveArchive` reengancha los adjuntos del archivo por identidad y `restoreAsset` vuelve a preparar los durables (`note_draft_asset_read`: solo nombres planos y con comprobación de memoria antes de leer) con un nombre saneado.
- **Cuándo se borra:** al guardar, con «Descartar» o `discard()`, y al cerrar el panel, también si está desmontado (pestaña o Space inactivo: `draftTokenForNotePanel`/`draftTokenToClear` en `draftTokens.js`), salvo que otro panel vivo comparta ruta y host. «Guardar como» borra el del token anterior y pasa al de la ruta nueva, con el mismo host.
- **Borradores viejos:** los de `<panelId>/draft.json` (formatos `docJson` y `doc`) que devuelve `note_open` se migran a un snapshot v2 con adjuntos durables y solo entonces se borran con `note_clear_staging_draft`, para no migrarlos dos veces.

**Historial:** vive en memoria en `carpinote-history` mientras el panel está abierto, sin repo en disco ni CLI `git`.

- Checkpoint tras 700 ms sin escribir y en cada acción estructural. Máximo 80 commits (`MAX_COMMITS`); los más viejos se aplastan en el core. `main` es la posición actual y `refs/capy/tip` la punta, para poder rehacer.
- `note_checkpoint` recibe solo descriptores (`name`, `stagedName`), sin bytes, con sus `trailers` (la marca `Asset` por adjunto). `CapyHost` los resuelve por identidad exacta y usa alias solo para los adjuntos de un salto.
- Se importa de `history.bundle` al abrir y se exporta un bundle v2 al guardar; `note_jump` deja los archivos del checkpoint en staging y devuelve su `stagedName`. Los checkpoints no guardados en el archivo se pierden al reiniciar.
- **Si la importación falla** (es atómica: no quedan refs parciales), la nota abre sin historial con `historyError` y un aviso; `note_history` y `note_jump` fallan con ese error, `note_save` y `note_checkpoint` no hacen commit, y al guardar se conserva el `history.bundle` original.

## 4. Exportar prompt

Genera `/tmp/capy-prompts/<slug>-<fecha>/prompt.md` y `assets/` con rutas de imagen absolutas. Las carpetas se crean con `0700` y `prompt.md` con `0600`, sin seguir symlinks (`O_NOFOLLOW`).

- Los assets salen del staging por su identidad (§3) y se copian con el nombre de exportación seguro del editor (`NN-<nombre>`). Un error al copiarlos se propaga, en vez de dejar el prompt con rutas rotas.
- En remoto rige el tope de `MAX_RPC_BYTES` y de memoria de §1.
- Se podan las exportaciones cuando hay más de 20 o tienen más de 24 h.
- **Acciones en la barra del editor:** «Exportar prompt» escribe el prompt y copia la ruta de `prompt.md`; «Pegar en la terminal de un agente» pega su markdown en la terminal del agente (pide confirmación y **no envía Enter**).

## 5. Editor multimedia (proyecto aparte)

carpinote (`Joacohbc/carpinote`, Rust + Tauri + Svelte) es una app independiente que comparte el formato v4 mediante `carpinote-core` y el historial mediante `carpinote-history`.
