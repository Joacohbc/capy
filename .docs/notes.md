# Notas `.capynote`

Panel nativo de tipo `note`, como los visores; no es un plugin (D21).

## 1. Formato

Un `.capynote` es un zip:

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
| **v3** (`FORMAT_VERSION`, `DOC_JSON_VERSION`) | Nota con texto e imágenes | capy |
| **v4** (`MEDIA_DOC_JSON_VERSION`) | Al menos un chip con `media: "video" | "audio"` | capy y el editor multimedia |

- Las imágenes nunca llevan `media`: una nota solo con imágenes sigue siendo v3.
- Video: `mp4`, `webm`, `mov`, `m4v`, `ogv`. Audio: `mp3`, `ogg`, `oga`, `opus`, `wav`, `m4a`, `flac`, `aac`. En `note.md` y en el prompt salen como link: `[Video: pie](assets/01-clip.mp4)`.
- capy muestra los medios («▶ Video #N», «♪ Audio #N») y edita el texto, pero no edita ni comprime medios. La reproducción depende de GStreamer del sistema.

### Compatibilidad hacia adelante

- **Campos desconocidos:** los bloques y los chips guardan los campos que capy no conoce (en el modelo, `extra`) y los reemiten tal cual al guardar; `meta.json` conserva los suyos como slices JSON crudos (`RawValue`) al fusionar el guardado, sin parsearlos a `serde_json::Value`, manteniendo el formato bonito y el orden de claves. Un chip con un campo futuro sobrevive a abrir, editar y guardar en capy. En las tablas, `colWidths` y `cellWrap` son campos propios (no van en `extra`); los anchos y el ajuste de celdas se editan en el DOM (`data-col-widths`, `data-cell-wrap`) y en `note.md` la tabla sale igual, sin columnas ni ajuste.
- **Archivos asociados:** un chip puede llevar `files: [{ archivePath, assetName }]` además de su adjunto principal. Al abrir se extraen a staging junto con el chip; al guardar viajan en el zip con el mismo prefijo `NN-` que su chip, así que se renombran juntos al reordenar la nota y se reescribe su `archivePath`. Se descartan entradas con `archivePath` repetido dentro del mismo chip o que coincida con el de un chip; dos chips duplicados pueden compartir el mismo archivo asociado y su `stagedName` sale solo del staging, nunca del JSON; la deduplicación no es un límite. Un archivo que no se pudo preparar (por ejemplo, ausente o no presente en staging) conserva su `archivePath` original y no se exporta con un nombre nuevo. Capy no los muestra, previsualiza ni exporta como imágenes.

### Umbrales de aviso

No hay límites duros de contenido: las notas pueden superar estos valores y capy pide confirmación antes de abrirlas o de hacer la acción que los cruza. Los umbrales viven solo en `capynote-core` (una sola fuente en Rust); `crates/capy-note/src/archive.rs` los reexporta y la UI los consulta a `packages/core-wasm` (`limits()` y `thresholdWarnings`).

| Umbral | Valor |
| --- | --- |
| Bloques / caracteres | 80 / 200 000 |
| Adjuntos (chips) | 20 |
| Tamaño por archivo | imagen 10 MB, audio 20 MB, video o cualquier otro archivo asociado o de extensión desconocida 50 MB |
| Tabla | 25 filas × 10 columnas |
| Archivo / descomprimido | 250 MB / 300 MB |
| Ratio de compresión | 100:1 |
| `history.bundle` | 50 MB (solo aviso; nunca recorta ni rechaza) |

- **Antes de abrir:** el editor recibe los bytes del zip y llama a `core.inspect` (WASM) antes de `core.open`: lee el directorio central y hace un escaneo en streaming de `doc.json` (sin materializar el documento) para contar chips, con un tope de 300 MB declarados: si `doc.json` lo supera no se escanea y se avisa «doc.json muy grande». También avisa si la memoria estimada para abrir supera la mitad de la memoria disponible y si `history.bundle` supera el umbral de 50 MB. El detalle y los avisos los formatea `packages/editor`; con avisos, el editor pide confirmación con «Abrir igual» y «Cancelar» (a través de `CapyHost` si hay confirmación nativa de capy o de su propio diálogo) y al cancelar muestra «Se canceló la apertura de la nota.» sin abrir el documento. En capy, `CapyHost.openFile` llama a `note_open` (que descarga y extrae en staging) y lee el archivo con `file_bytes`; el comando `note_inspect(token, path, host)` se conserva en el backend con la misma API de la parte A para inspecciones por ruta y caché remota (`{ entries, compressedBytes, uncompressedBytes, largest, ratio, warnings }`), aunque el editor actual ya no lo invoca.
- **Mientras se edita:** `thresholdWarnings(before, after)` (WASM, `capynote-core`) indica solo los umbrales que una acción cruza (antes ≤ límite < después) entre adjuntos, tamaño de archivo, tamaño total, bloques, filas/columnas de tabla y caracteres. El editor pide confirmación antes de continuar sin tocar el DOM ni el historial; si se acepta, ejecuta la acción completa sin recortar contenido ni archivos.
- **Versión futura:** la versión de origen se lee de `doc.json` y `meta.json` del archivo en disco al abrir (también al restaurar un borrador) y se entrega como `sourceVersion`; si es mayor que 4, la nota se abre en solo lectura: sin edición, sin guardar y sin checkpoints ni commits de historial, con un aviso. La versión ausente vale 3; una versión presente que no sea un entero no negativo (`4.5`, `"v5"`, negativa) cuenta como futura desconocida. Como segunda defensa, `note_save` y `pack` leen la versión del archivo destino antes de escribir y `note_checkpoint` la versión de origen guardada en staging, y rechazan con un error en español si es mayor que 4.

### Bloqueos de seguridad

Solo se niega la operación cuando está en riesgo el dispositivo o la integridad de los datos:

- **Rutas inseguras y forma del historial:** el zip rechaza las rutas absolutas, con `..` o que escapan del archivo; los nombres de assets pasan por `is_plain_name`. El historial es un bundle git no confiable y lo valida `capynote-history` al importarlo: rechaza prerrequisitos y capacidades desconocidas, verifica el trailer SHA-1 del pack y cada id de objeto, y valida con `capynote-core` la forma fija de cada árbol alcanzable (raíz solo con `note.md`, `doc.json` y `meta.json` como blobs regulares `100644` o `100755` — el bit ejecutable se ignora — y opcionalmente un árbol `assets` con blobs regulares de nombres planos; nada de symlinks, submódulos, subárboles bajo `assets`, dotfiles ni `.gitattributes`/`.gitmodules`/`.gitignore`). Ya no hay checkout del historial a disco, así que se eliminaron la sobrescritura de atributos de git, el manejo de symlinks del checkout, el recorrido `git ls-tree` en streaming y el CLI `git`; los assets de un salto se escriben en staging con permisos `0644` después de validar el objetivo. `note_stage_file` y `note_stage_bytes` también escriben `0644`.
- **Espacio libre e inodos:** antes de extraer (`unpack`), antes de escribir (`pack`, `note_stage_bytes`, `note_stage_file` y el cacheo remoto de `note_inspect`/`note_open`) se consulta el espacio libre del sistema de archivos destino con `statvfs` y se rechaza si lo necesario más un margen de `max(512 MiB, 5 % del disco)` no entra. Al saltar a un checkpoint se comprueba el espacio y los inodos de staging para los assets que se van a escribir (`bytes + entradas × 4096`; inodos con `f_favail >= entradas + max(10_000, 1 % de f_files)`, omitiendo el chequeo cuando `f_files == 0` en sistemas de inodos dinámicos); la extracción también comprueba inodos. El historial ya no escribe un árbol git en disco: importar un bundle es solo memoria, con el presupuesto de memoria que pasa el host. Si la restauración falla (bundle corrupto, forma de árbol inválida o sin memoria), el historial queda vacío y se marca el error: la nota se abre igual sin historial, se devuelve `historyError`, el panel muestra el aviso, `note_history` y `note_jump` fallan con ese error (la lista de checkpoints se reemplaza por el aviso y no se pueden saltar). Como la importación es atómica, si falló no hay refs parciales: `note_save` y `note_checkpoint` no hacen commit ni exportan, el guardado empaqueta el `history.bundle` original sin cambios y mantiene el aviso.
- **Memoria libre:** al abrir (`unpack`) `doc.json` y `meta.json` se leen como texto crudo y se guardan así en `Contents`; `capynote-core` solo extrae versión y título con una cabecera mínima que ignora el resto de los campos sin asignar, y el JSON se parsea en JS. El escáner estructural en streaming de `capynote-core` sobre `doc.json` cuenta bytes crudos, valores JSON, bytes de cadenas, saltos de línea, bloques, celdas de tabla y chips, y la estimación es `raw_json_bytes × 8 + json_values × 96 + (blocks + table_cells + chips) × 4096 + line_breaks × 512 + note.md × 4` (y `raw × 8 + values × 96` para `meta.json`): `8` cubre el String de Rust, la copia escapada por IPC (hasta 2×) y el string de JS; `96` cubre el parseo de JavaScriptCore (medido en JSC: `[{"<clave distinta>":0},...]` 30,8 bytes de RSS por byte crudo, `[[[]],...]` 28,5, `[[],...]` 24,3, `[{},...]` 24,0; ~62 bytes por valor con al menos 2 bytes crudos por valor, más el segundo modelo de `hydrate`, redondeado ×1,5); `4096` cubre un nodo DOM de bloque, chip o celda (`td` + slot de cursor + cajas de layout); `512` cubre cada `\n` o `\u000a` decodificado dentro de un string, que el editor (`packages/editor`) convierte en un `<br>`/line box. Se rechaza si lo necesario más un margen de `max(512 MiB, 10 % de la RAM total)` no entra en la memoria disponible (`MemAvailable` de `/proc/meminfo`, con `libc::sysinfo` como respaldo). `note_inspect` usa la misma estimación y agrega un aviso cuando lo necesario supera la mitad de la memoria disponible, para avisar antes del bloqueo. Los borradores se estiman con el mismo escáner antes de devolverlos en `note_open`; el historial importa el bundle contra un presupuesto de memoria (`available - max(512 MiB, 10 % de la RAM total)`, con topes duros de 20 000 objetos, 512 MiB y 50 eslabones de delta) antes de materializar objetos, y al saltar a un checkpoint comprueba la memoria estimada de `doc.json`/`meta.json`/`note.md` y los assets antes de escribir staging.
- **Cabeceras zip que mienten:** al extraer se cuentan los bytes reales de cada entrada y se corta con error si produce más que su tamaño descomprimido declarado.
- **Versión más nueva:** se rechaza sobrescribir una nota cuyo `doc.json` o `meta.json` tenga una versión superior a 4; `capynote-core` también rechaza guardar JSON con más de 128 niveles de anidamiento.

## 2. Arquitectura

- **Rust (`crates/capy-note`):** host fino sobre `capynote-core` (zip, límites, compatibilidad, estimación de memoria y forma del historial) y `capynote-history` (historial git nativo en memoria sobre crates `gix-*`), consumidos por dependencia de ruta relativa temporal `../capynote` (D51); `archive.rs` reexporta las constantes del core. Maneja el staging en disco, las comprobaciones de espacio/inodos/memoria con `statvfs` y las estimaciones del core, la escritura atómica (`.tmp` + `rename`) y los errores en español; los comandos de `notes.rs` conservan la caché remota y la API de la UI. Sin Tauri (D23).
- **Comandos Tauri (`app/src-tauri/src/notes.rs`):** `note_create`, `note_inspect`, `note_open`, `note_draft`, `note_stage_bytes`, `note_stage_file`, `note_discard_staged`, `note_discard_cached`, `note_save`, `note_checkpoint`, `note_history`, `note_jump`, `note_close`, `note_gc`, `note_export_prompt`. Sus nombres se declaran una sola vez como solo de escritorio en `crates/capy-host` (`DESKTOP_ONLY`, D42) y la API de la parte A se mantiene sin cambios; la consume `CapyHost`.
- **Binarios por IPC:** las imágenes se muestran con `file_bytes` (bytes crudos → blob URL) y las pegadas entran como cuerpo crudo en `note_stage_bytes`. El zip se lee con `file_bytes` y se empaqueta/abre en WASM (`packages/core-wasm`); al guardar, `CapyHost` abre el zip empaquetado por el editor, stagea sus adjuntos con `note_stage_bytes` y llama a `note_save` con el payload para que Rust reempaquete y actualice el historial. **Nunca pasan como JSON ni base64.**
- **Editor (`app/src/notes`):** `CapyNotePanel.svelte` es un envoltorio fino sobre `NoteEditor` de `capynote` (`../capynote/packages/editor`, D51) y `ViewerShell`; `capyHost.js` implementa `NoteHost` con `invoke`: `openFile` (`note_open` + `file_bytes`; restaura borradores como zip almacenado), `saveFile` (`note_save` con el payload del zip abierto), staging (`note_stage_bytes`/`file_bytes`, selector nativo), historial (`note_history`/`note_checkpoint`/`note_jump`) y las acciones «Exportar prompt» y «Pegar en la terminal de un agente». `features.history` es `true`, `features.clipboardImage` sigue el portapapeles de escritorio de capy, la confirmación usa el diálogo nativo de capy cuando está disponible y el editor recibe el `t()` de capy. Capy mapea los tokens `--cn-*` a los suyos en `.capy-note` (`app/src/theme.css`). El modelo `doc.json ↔ DOM`, los serializadores, las tablas, deshacer y pegar viven en `packages/editor`.
- **Deshacer y pegar:** los proporciona `packages/editor` (snapshots propios y pegado plegado de textos largos como «Texto pegado #N»).

## 3. Staging e historial

- Cada panel tiene su carpeta `$XDG_STATE_HOME/capy/notes/<panelId>/` con `assets/`, `draft.json`, `history.bundle` y la caché remota. El token del panel solo admite `[A-Za-z0-9_-]`, hasta 64 caracteres (`stage_dir`). `draft.json` es texto JSON opaco: `CapyHost` lo envía con `JSON.stringify` en cada checkpoint (`note_draft`) con `{ path, markdown, docJson, title, meta, sourceVersion, assets }`, Rust lo guarda tal cual y solo lee `path` con un visitante de cabecera que ignora el resto sin asignar; antes de devolverlo en `note_open` aplica la comprobación estructural de memoria y `CapyHost` lo parsea y lo convierte en un zip almacenado para el editor (también acepta el borrador anterior con `doc` hidratado).
- La carpeta vive mientras exista el panel: una nota sin guardar sobrevive a reiniciar la UI (hot exit, D13). Se borra al cerrar el panel junto con su repositorio en memoria; al arrancar se limpian las huérfanas (`note_gc` → `remove_orphans`).
- Una nota nueva desde la paleta nace sin archivo (`path` vacío) y el primer `Ctrl+S` abre «Guardar como» en la carpeta del espacio. Desde el explorador se crea el archivo al momento.
- **Historial:** vive en memoria en `crates/capynote-history` mientras el panel está abierto (no hay repo git en disco ni CLI `git`; el historial funciona siempre). Checkpoint tras 700 ms sin escribir y en cada acción estructural. Máximo 80 commits (`MAX_COMMITS`); los más viejos se aplastan en el core. `main` es la posición actual y `refs/capy/tip` la punta, para poder rehacer. Al abrir una nota con historial se importa su `history.bundle` validando forma de árbol y presupuesto de memoria; al guardar se exporta un bundle v2 real con `history.bundle` y al saltar a un checkpoint se devuelven sus archivos en staging (assets `0644`). Al reiniciar el proceso, el historial vuelve a importarse del `history.bundle` que quedó en staging (los checkpoints sin guardar de la sesión no se persisten). Si la importación falla, el bundle original se conserva intacto.

## 4. Exportar prompt

Genera `/tmp/capy-prompts/<slug>-<fecha>/prompt.md` y `assets/` con `umask 077` y rutas de imagen absolutas. Se podan las exportaciones cuando hay más de 20 o tienen más de 24 h. En la barra de acciones del editor hay dos acciones del host: «Exportar prompt» escribe el prompt y copia su ruta (`prompt.md`); «Pegar en la terminal de un agente» escribe el prompt y pega su markdown en la terminal del agente (pide confirmación y **no envía Enter**).

## 5. Editor multimedia (proyecto aparte)

App independiente de capynote (Rust + Tauri + Svelte; este repo `capynote`) que comparte el formato v4 mediante `capynote-core` y el historial nativo mediante `capynote-history`. Hará edición de imágenes (flechas, rectángulos, texto, pixelar, recortar), corte y compresión de video (H.264/AV1, audio Opus, con `ffmpeg`/`ffprobe` por CLI) y grabación de pantalla (`xdg-desktop-portal` + PipeWire, `x11grab` en X11). Falta decidir el nombre público y el repo en GitHub.
