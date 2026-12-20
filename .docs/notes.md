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

No hay límites duros de contenido: las notas pueden superar estos valores y capy pide confirmación antes de abrirlas o de hacer la acción que los cruza. Los umbrales viven en `app/src/notes/doc.js` y `crates/capy-note/src/archive.rs`; un test de Vitest lee las constantes de `archive.rs` y falla si no coinciden.

| Umbral | Valor |
| --- | --- |
| Bloques / caracteres | 80 / 200 000 |
| Adjuntos (chips) | 20 |
| Tamaño por archivo | imagen 10 MB, audio 20 MB, video o cualquier otro archivo asociado o de extensión desconocida 50 MB |
| Tabla | 25 filas × 10 columnas |
| Archivo / descomprimido | 250 MB / 300 MB |
| Ratio de compresión | 100:1 |

- **Antes de abrir:** `note_inspect(token, path, host)` lee el directorio central del zip y hace un escaneo en streaming de `doc.json` (sin materializar el documento) para contar chips, con un tope de 300 MB declarados: si `doc.json` lo supera no se escanea y se avisa «doc.json muy grande». También avisa si la memoria estimada para abrir supera la mitad de la memoria disponible. Devuelve `{ entries, compressedBytes, uncompressedBytes, largest, ratio, warnings }`. Los adjuntos se cuentan desde `doc.json`, no por cada archivo de `assets/` (los asociados no cuentan). En notas remotas el archivo se descarga una sola vez y se guarda en staging junto a su ruta y `file_version`; `note_open` lo reutiliza solo si ambos coinciden. Si hay avisos, el panel muestra la confirmación con los tamaños y la lista, con «Abrir igual» y «Cancelar»; cancelar limpia la caché y deja el mensaje en el panel sin extraer nada. Un error de `note_inspect` no impide abrir: lo reporta `note_open`.
- **Mientras se edita:** `thresholdWarnings(before, after)` en `doc.js` indica solo los umbrales que una acción cruza (antes ≤ límite < después) entre adjuntos, tamaño de archivo, tamaño total, bloques, filas/columnas de tabla y caracteres. El panel pide confirmación antes de continuar sin tocar el DOM ni el historial; si se acepta, ejecuta la acción completa sin recortar contenido ni archivos.
- **Versión futura:** la versión de origen se lee de `doc.json` y `meta.json` del archivo en disco al abrir (también al restaurar un borrador) y se entrega como `sourceVersion`; si es mayor que 4, la nota se abre en solo lectura: sin edición, sin guardar y sin checkpoints ni commits de historial, con un aviso. La versión ausente vale 3; una versión presente que no sea un entero no negativo (`4.5`, `"v5"`, negativa) cuenta como futura desconocida. Como segunda defensa, `note_save` y `pack` leen la versión del archivo destino antes de escribir y `note_checkpoint` la versión de origen guardada en staging, y rechazan con un error en español si es mayor que 4.

### Bloqueos de seguridad

Solo se niega la operación cuando está en riesgo el dispositivo o la integridad de los datos:

- **Rutas inseguras, forma del historial y symlinks:** se rechazan las rutas absolutas, con `..` o que escapan del zip; los nombres de assets pasan por `is_plain_name`. Antes de cualquier checkout del historial (restaurar `main` o saltar a un checkpoint) se valida la forma fija del árbol recorriendo `git ls-tree -r -t -l <rev>` en streaming: la raíz solo puede tener `note.md`, `doc.json` y `meta.json` (blobs regulares `100644` o `100755`; el bit ejecutable se ignora) y opcionalmente un árbol `assets` (`040000`); `assets` solo puede contener blobs regulares `100644` o `100755` con nombres planos, sin subárboles; se rechazan symlinks (`120000`), submódulos (`160000`), subárboles bajo `assets`, dotfiles y cualquier `.gitattributes`/`.gitmodules`/`.gitignore` u otra entrada. Al escribir checkpoints se copian los archivos con permisos `0644`, `core.fileMode=false` y `note_stage_file`/`note_stage_bytes` también escriben `0644`; al cargar el historial las copias en staging de assets se recrean `0644`. Las líneas de árbol cuentan como entradas para espacio e inodos. Como defensa en profundidad, antes de cada checkout se escriben `* -text -ident -filter -diff -working-tree-encoding -eol` en `$GIT_DIR/info/attributes`, se configura `core.symlinks=false` y `core.attributesFile` apunta a un archivo vacío dentro de `$GIT_DIR`; además, al leer o copiar `doc.json`, `meta.json`, `note.md` y `assets/` se usa `symlink_metadata`/`O_NOFOLLOW`, se exige archivo regular y se lee con `Read::take(tamaño)`; los no regulares se omiten con aviso.
- **Espacio libre e inodos:** antes de extraer (`unpack`), antes de escribir (`pack`, `note_stage_bytes`, `note_stage_file`, las copias de `history::checkpoint` y el cacheo remoto de `note_inspect`/`note_open`) se consulta el espacio libre del sistema de archivos destino con `statvfs` y se rechaza si lo necesario más un margen de `max(512 MiB, 5 % del disco)` no entra. Al restaurar o saltar el historial se recorre `git ls-tree -r -t -l` en streaming (sin bufferizar la salida) sumando `entradas × (4096 + 128) + bytes` (incluidas las líneas de árbol) y comprobando el espacio y los inodos (`f_favail >= entradas + max(10_000, 1 % de f_files)`; si `f_files == 0`, como en sistemas de inodos dinámicos, se omite la comprobación de inodos) antes de `git reset --hard`; la carga de assets en staging también comprueba su espacio. Antes de saltar a un checkpoint se comprueban también el espacio de los assets en staging, la estimación de memoria de `doc.json`/`meta.json`/`note.md` leídos del commit (`git cat-file blob` en streaming) y se recuerda `main` para volver a él si algo falla después del reset. Si la restauración falla, la nota se abre igual sin historial: se devuelve `historyError`, el panel muestra el aviso, `note_history` y `note_jump` fallan con ese error (la lista de checkpoints se reemplaza por el aviso y no se pueden saltar). Si se alcanzaron a descargar refs antes del fallo, un guardado o checkpoint hace commit sobre ellas, conserva los commits viejos en el bundle exportado y limpia el aviso; si el fallo fue antes o durante el fetch y no hay refs (`status.current == None`), `note_save` y `note_checkpoint` no hacen commit ni exportan: el guardado empaqueta el `history.bundle` original sin cambios y mantiene el aviso.
- **Memoria libre:** al abrir (`unpack`) `doc.json` y `meta.json` se leen como texto crudo y se guardan así en `Contents`; Rust solo extrae versión y título con una cabecera mínima que ignora el resto de los campos sin asignar, y el JSON se parsea en JS. El escáner estructural en streaming sobre `doc.json` cuenta bytes crudos, valores JSON, bytes de cadenas, saltos de línea, bloques, celdas de tabla y chips, y la estimación es `raw_json_bytes × 8 + json_values × 96 + (blocks + table_cells + chips) × 4096 + line_breaks × 512 + note.md × 4` (y `raw × 8 + values × 96` para `meta.json`): `8` cubre el String de Rust, la copia escapada por IPC (hasta 2×) y el string de JS; `96` cubre el parseo de JavaScriptCore (medido en JSC: `[{"<clave distinta>":0},...]` 30,8 bytes de RSS por byte crudo, `[[[]],...]` 28,5, `[[],...]` 24,3, `[{},...]` 24,0; ~62 bytes por valor con al menos 2 bytes crudos por valor, más el segundo modelo de `hydrate`, redondeado ×1,5); `4096` cubre un nodo DOM de bloque, chip o celda (`td` + slot de cursor + cajas de layout); `512` cubre cada `\n` o `\u000a` decodificado dentro de un string, que `dom.js` convierte en un `<br>`/line box. Se rechaza si lo necesario más un margen de `max(512 MiB, 10 % de la RAM total)` no entra en la memoria disponible (`MemAvailable` de `/proc/meminfo`, con `libc::sysinfo` como respaldo). `note_inspect` usa la misma estimación y agrega un aviso cuando lo necesario supera la mitad de la memoria disponible, para avisar antes del bloqueo. Los borradores se estiman con el mismo escáner antes de devolverlos en `note_open`, y el historial hace lo mismo al cargar o saltar a un checkpoint.
- **Cabeceras zip que mienten:** al extraer se cuentan los bytes reales de cada entrada y se corta con error si produce más que su tamaño descomprimido declarado.
- **Versión más nueva:** se rechaza sobrescribir una nota cuyo `doc.json` o `meta.json` tenga una versión superior a 4.

## 2. Arquitectura

- **Rust (`crates/capy-note`):** lectura y escritura del zip (crate `zip`, solo deflate), escritura atómica (`.tmp` + `rename`), umbrales de aviso, bloqueos de seguridad e historial git. Sin Tauri (D23).
- **Comandos Tauri (`app/src-tauri/src/notes.rs`):** `note_create`, `note_inspect`, `note_open`, `note_draft`, `note_stage_bytes`, `note_stage_file`, `note_discard_staged`, `note_discard_cached`, `note_save`, `note_checkpoint`, `note_history`, `note_jump`, `note_close`, `note_gc`, `note_export_prompt`.
- **Binarios por IPC:** las imágenes se muestran con `file_bytes` (bytes crudos → blob URL) y las pegadas entran como cuerpo crudo en `note_stage_bytes`. **Nunca pasan como JSON ni base64.**
- **Editor (`app/src/notes`):** `contenteditable` sobre un DOM plano, un elemento por bloque con `data-type`. Dos serializadores puros y testeables (`doc.json ↔ DOM`, en `doc.js` y `dom.js`). Enter, Backspace, Tab y pegar se manejan a mano; el resto de la escritura es nativa.
- **Deshacer:** stack propio de snapshots: 200 entradas, 4 MB, agrupación de 500 ms.
- **Pegar:** un texto plano de 8 líneas o más (o más de 1200 caracteres) queda plegado como «Texto pegado #N»; sale como bloque de código en el markdown.

## 3. Staging e historial

- Cada panel tiene su carpeta `$XDG_STATE_HOME/capy/notes/<panelId>/` con `assets/`, `repo/` y `draft.json`. El token del panel solo admite `[A-Za-z0-9_-]`, hasta 64 caracteres (`stage_dir`). `draft.json` es texto JSON opaco: JS lo envía con `JSON.stringify`, Rust lo guarda tal cual y solo lee `path` con un visitante de cabecera que ignora el resto sin asignar; antes de devolverlo en `note_open` aplica la comprobación estructural de memoria y JS lo parsea.
- La carpeta vive mientras exista el panel: una nota sin guardar sobrevive a reiniciar la UI (hot exit, D13). Se borra al cerrar el panel; al arrancar se limpian las huérfanas (`note_gc` → `remove_orphans`).
- Una nota nueva desde la paleta nace sin archivo (`path` vacío) y el primer `Ctrl+S` abre «Guardar como» en la carpeta del espacio. Desde el explorador se crea el archivo al momento.
- **Historial:** repo git en `repo/` (CLI de `git`, D11). Checkpoint tras 700 ms sin escribir y en cada acción estructural. Máximo 80 commits (`MAX_COMMITS`); los más viejos se aplastan. `main` es la posición actual y `refs/capy/tip` la punta, para poder rehacer. Al guardar se escribe `history.bundle` (`git bundle create --all`); al abrir se restaura validando la forma del árbol y comprobando espacio e inodos antes del checkout, con la sobrescritura de atributos de git para que nada transforme el contenido. Al saltar a un checkpoint se valida la forma del objetivo y se comprueban espacio, staging y memoria (escáner sobre `doc.json`, `meta.json` y tamaño de `note.md`). Sin `git`, el historial se desactiva y el bundle se conserva intacto.

## 4. Exportar prompt

Genera `/tmp/capy-prompts/<slug>-<fecha>/prompt.md` y `assets/` con `umask 077` y rutas de imagen absolutas. Se podan las exportaciones cuando hay más de 20 o tienen más de 24 h. Acciones: copiar ruta, copiar markdown, o pegar en la terminal de un agente (pide confirmación y **no envía Enter**).

## 5. Editor multimedia (proyecto aparte)

App independiente en Rust que comparte el formato v4 mediante `capy-note`. Hará edición de imágenes (flechas, rectángulos, texto, pixelar, recortar), corte y compresión de video (H.264/AV1, audio Opus, con `ffmpeg`/`ffprobe` por CLI) y grabación de pantalla (`xdg-desktop-portal` + PipeWire, `x11grab` en X11). Falta decidir el toolkit de GUI, el nombre y el repo.
