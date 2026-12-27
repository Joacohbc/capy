# Pruebas

Todo se compila y prueba **dentro del devcontainer**; nada se instala en el host ([dev-environment.md](dev-environment.md)). CI corre lo mismo en cada PR y push a `main` ([releases.md §1](releases.md#1-ci)).

## 1. Suites

| Suite | Comando (en `/workspaces/capy`) | Qué cubre |
| --- | --- | --- |
| Frontend | `cd app && pnpm test` (Vitest + happy-dom) | Módulos puros de `app/src/**` con `*.test.js` al lado, más `app/src/plugins/plugins.test.js` para los parsers de `plugins/` |
| Rust | `cargo test --workspace` (CI usa `--release`) | Tests unitarios en cada crate y en `app/src-tauri`, más la integración del daemon |
| Un crate | `cargo test -p capy-core` (o `capyd`, `capy-note`, `capy-term`, `capy-proto`) | Ciclo rápido |
| Integración del daemon | `cargo test -p capyd --test daemon` | `crates/capyd/tests/daemon.rs`: daemon real en un `XDG_RUNTIME_DIR` temporal |

## 2. Seams y cómo se prueban

| Seam | Dónde | Cómo |
| --- | --- | --- |
| Emulador | `crates/capy-term/src/tests.rs` | Bytes ANSI → frames (colores, wide chars, filas modificadas, resize, scroll) |
| Protocolo | `crates/capy-proto` | Ida y vuelta de encode/decode; mensaje desconocido → `is_decode_error` |
| Daemon | `crates/capyd/tests/daemon.rs`, `crates/capy-host/src/daemon.rs` (tests) | `Spawn` → `Attach` → frame esperado; input que llega a la shell; cerrar el cliente y reconectar con el mismo contenido; eventos de sesión que llegan entre `Spawned`/`Attached` y `listen` se entregan al registrar el canal y no se pierden; `Agent` sin adjuntar no ocupa lugares tempranos ni deja sin cupo a sesiones nuevas, y al llegar al tope se desaloja la sesión más vieja |
| Agentes | `crates/capyd/src/agents.rs` (tests en el archivo) | `Tracker` con tiempos simulados; reconocimiento por `comm` y por script |
| Layout | `app/src/layout/model.test.js`, `workspace.test.js` | Auto-split, cerrar (colapsa el padre), intercambiar, mover entre pestañas y espacios, zoom, flotantes, serializar/`sanitize` |
| Keymap | `app/src/keymap/keymap.test.js` | Tecla física + contexto → comando; `keys.json` que reemplaza o desactiva |
| Git | `crates/capy-core/src/git.rs` (tests) + `app/src/git/*.test.js` | Parseo de `--porcelain=v2 -z`, stage por bloque, grafo |
| Archivos | `crates/capy-core/src/fs.rs`, `files.rs`, `backups.rs`, `state.rs` | Versión esperada, escritura atómica, topes, JSON corrupto → `.bak` |
| Comandos compartidos | `crates/capy-host/tests/{contract,dispatch}.rs` | Todo `invoke("…")` de la UI declarado una vez; `main.rs` sirve exactamente `DESKTOP_ONLY`; los comandos que no deben adelantarse son `ordered`; argumentos camelCase, errores tipados y respuestas binarias del despachador JSON |
| Interfaz web | `crates/capy-web/tests/integration.rs`, `app/src/lib/{web-transport,platform}.test.js`, `app/src/commands/availability.test.js` | Token en el primer mensaje del WebSocket, `Origin`, cabeceras, `hello`; un comando por área; dos navegadores con vigilancias propias; reconexión con reenganche y backoff; comandos ocultos por feature. Requiere `cargo build -p capyd` antes de `cargo test -p capy-web` |
| Interfaz web en teléfonos | `app/src/lib/viewport.test.js`, `app/src/terminal/{ime,touch}.test.js` | Alto visible y teclado abierto en iOS y Android, rotación, tablet, pantalla dividida y zoom con dos dedos (`nextView`); composición, sugerencias, borrado, seleccionar todo, emoji y puntuación de iOS (`LiveInput`); teclas de la barra, modificadores de un solo uso y desplazamiento con el dedo. Son medidas y textos simulados, sin navegador |
| Búsqueda e índice | `crates/capy-core/src/search.rs`, `index.rs` | Árboles temporales con `.gitignore`, topes, cancelación |
| Notas | `crates/capy-note/src/tests.rs`, `crates/capy-note/tests/fixtures.rs`, `app/src-tauri/src/notes.rs` (tests), `app/src-tauri/src/main.rs` (tests), `app/src/notes/capyHost.test.js` | Ida y vuelta del zip a través de `carpinote-core`, bloqueos de seguridad, fixtures golden byte a byte, historial en memoria (`carpinote-history`) con checkpoint/salto/recorte/exportar/reimportar, mapeo seguro de nombres aceptados por capy (`aux.png`, `a:b.png`) al extraer y al saltar, rechazo de symlinks/bundles gigantes en `history.bundle` y token `drafts` reservado, smoke tests de abrir/guardar un fixture y de checkpoints por los ayudantes de los comandos; `CapyHost` con `invoke` simulado (inspección/confirmación antes de extraer y `openCancelled` → `note_discard_cached`, abrir la copia validada, migración a v2 de ambos formatos de borrador viejo con adjuntos durables y recarga sin re-migrar, borradores v2 por token de ruta y host o único sin título con adjuntos durables antes del snapshot y `restoreAsset` con nombres saneados, «Guardar como» que limpia el token anterior y cambia de ruta conservando el host, limpieza de borradores de paneles desmontados compartidos entre paneles, guardar con su versión, staging y archivos asociados, historial status/checkpoint por identidad/jump con `stagedName`, `historyError` con reintento, acciones, `exportSelection` y `openUrl` con lista blanca `http:`/`https:`/`mailto:`), `CapyNotePanel` (sucio inmediato, `saveNow`, `discard` que llama al editor, arrastre de explorador y del SO), `capy-note`/`notes.rs` (memoria antes de leer, extracción en streaming, archivos asociados, borradores `0700`/`0600` atómicos, symlinks rechazados, adjuntos durables, tope de export remota y copia de export con error) y `main.rs` (guard de navegación solo al origen exacto de la app, sin puertos ni credenciales). El modelo `doc.json ↔ DOM`, los golden de `note.md`/`doc.json` y los tests de los componentes del editor viven en `../capynote/packages/editor` (`pnpm test` allí) |
| i18n | `app/src/lib/i18n.test.js` | Cada `t("…")` tiene traducción, las cadenas del editor de carpinote enrutadas por `CapyHost` están en `en.js` y los placeholders coinciden |
| Imports | `app/src/imports.test.js` | Ningún import relativo en `app/src` (solo alias `@/`, `@assets/`, `@plugins/`) |
| Plugins | `crates/capy-host/src/plugins.rs` (tests), `crates/capy-host/tests/dispatch.rs`, `crates/capy-web/tests/integration.rs`, `app/src/plugins/{plugins,url}.test.js` | Permisos aplicados por comando; muestreos por cliente que llegan al que los pidió y se borran al irse; `/capy-plugin/<clave>/` solo con la clave del `hello`; íconos por nombre; rutas que no escapan de la carpeta (también codificadas); manifiestos incluidos válidos (con sus sprites y SVG vivos); parsers; `pluginPets` |
| Mascotas | `app/src/pets/pets.test.js` | Validación de `contributes.pets` y `contributes.tiles`, máquina de estados con `rng` fijo, pisos, caídas, saltos, escalones, vuelo y plataformas, comida, mundo de tiles, estructuras, deshacer, instancias. Además, que `skills/pet-creator` valide con los mismos límites, que `compose.mjs` genere un sheet válido y que los SVG vivos incluidos tengan el tamaño del frame, sin scripts ni referencias externas y con la primera pose en cada parte |
| Ícono de app | `app/src-tauri/src/app_icon.rs` | Selección de variante por defecto (`peek`), que los builds locales (sin `CAPY_RELEASE`) usen siempre `testing` sin tocar íconos del escritorio |

**Qué comprobar en un teléfono real** (ningún test automático lo verifica; hacerlo en Android con Chrome y en iOS con Safari al tocar esta parte):

- Con el teclado abierto se ven la línea que se escribe, la barra de teclas y los diálogos, también al rotar.
- Escribir con sugerencias y autocorrección, borrar manteniendo pulsado y dictar dejan en la shell el mismo texto que muestra el teclado.
- Tocar abre el teclado, también después de ocultarlo; arrastrar solo desplaza, y pulsar la barra de teclas no lo abre ni lo cierra.
- Pegar con el botón (con HTTPS) y con el teclado (sin HTTPS).

**Reglas**

- Todo arreglo de un bug viene con un test que lo reproduce.
- La lógica nueva va a un módulo puro (JS) o a un crate sin Tauri (Rust) para poder probarla; los componentes `.svelte` y los `#[tauri::command]` quedan finos.
- Tests de Rust que tocan disco o git usan carpetas temporales, nunca `~/.config/capy` ni `~/.local/state/capy`.
- Un test que modifica un archivo de `plugins/` lo deja horneado en el próximo binario (`include_dir!`): restaurarlo antes de compilar en release.

## 3. Puertas de rendimiento

`bench/bench.sh [escenario…]` corre capy en release bajo Xvfb (render por software) y escribe `bench/results/gates.md` (ignorado por git) con una fila por puerta. Escenarios: `idle`, `terminals`, `editor`, `flood`, `latency`, `reattach`, `startup`. Los límites son los criterios 1–7 de [product.md §4](product.md#4-criterios-de-aceptación-de-la-v1) y **deben pasar antes de cada release**.

| Script | Uso |
| --- | --- |
| `bench/idle.sh [asentar] [medir]` | CPU y PSS en reposo de capy y sus procesos WebKit. Para comparar antes y después de un cambio visual. |
| `bench/shot.sh <salida.png> [marca] [VAR=valor…]` | Captura cuando aparece una marca de `CAPY_BENCH`. |
| `bench/drive.sh <salida.png> <acción>…` | Lanza capy, manda acciones `xdotool` (`key:`, `type:`, `click:`…) y captura. Sirve para revisar la UI. |

Variables de bench que lee `app/src-tauri/src/main.rs`: `CAPY_BENCH`, `CAPY_BENCH_CMD`, `CAPY_BENCH_EXPECT`, `CAPY_BENCH_LATENCY`, `CAPY_BENCH_OPEN`, `CAPY_BENCH_TERMINALS`.

## 4. Instancias temporales y builds locales

Todo build local (sin `CAPY_RELEASE`) debe distinguirse siempre a simple vista de la instalación de producción:

- **Ícono de testing obligatorio:** usa siempre el logo con casquito de obra (`assets/app-icons/testing.svg` para la ventana y `assets/capy-testing.svg` dentro de la UI), ignorando `ui.appIcon` y sin sobrescribir nunca los íconos instalados en `~/.local/share/icons/hicolor`.
- **Clase y título propios:** antes de iniciar GTK fija `WM_CLASS = "capy-testing"` (`g_set_prgname`) y el título `"capy (testing)"`, para que el Alt-Tab y el panel del escritorio no lo agrupen ni lo reemplacen con el ícono de `capy.desktop`.
- **Aislamiento de instancia temporal:** para probar en el host sin tocar el `capy`/`capyd` principal del usuario, lanzar `target/release/capy` con `XDG_RUNTIME_DIR`, `XDG_STATE_HOME` y `XDG_CONFIG_HOME` apuntando a una carpeta temporal en `/tmp/capy-test-…` (con permisos `0700` en el runtime dir).
