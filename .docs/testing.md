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
| Control por consola y MCP | `crates/capy-core/tests/control.rs`, `app/src/control/handlers.test.js` | Argumentos, límites, identidad y protocolo MCP; cada comando del catálogo tiene su función en la UI y `run` solo acepta los permitidos |
| Preguntas de los agentes | `app/src/questions/*.test.js`, `app/src/viewers/{offline,drawing}.test.js`, `crates/capy-core/src/control/shelf.rs`, `app/src-tauri/src/{control,focus}.rs` | Texto de la respuesta, cuándo se puede enviar, dos ventanas a la vez, panel y teclado; dibujos que cargarían algo; un solo envío con 20 pedidos simultáneos, archivos privados y sus topes; a qué terminal llega y cuántos pedidos se atienden. Que un diagrama no use la red se comprueba con la app real y un servidor local |
| Tableros de los agentes | `app/src/boards/*.test.js`, `crates/capy-core/src/control/{board,shelf}.rs`, `app/src-tauri/src/board.rs` | Documento y CSP, componentes, cuántos corren y cuándo terminan, dónde se dibuja y qué capas la ocultan (falla si aparece una nueva), mensajes no confiables y sus topes, atajos y zoom. En un navegador, `frame.test.js` cubre el documento y los mensajes del marco. Que no haya red, que un bucle no congele capy y que la vista siga a su panel se comprueban con la app real |
| Memoria de los Spaces | `crates/capy-core/src/space_memory/`, `crates/capy-core/tests/uninstall.rs`, `app/src/control/handlers.test.js` | Con git real y carpetas temporales: un commit por escritura que se revierte solo, cambios hechos por fuera (también durante una escritura), una escritura cortada, tareas tomadas a la vez, topes, enlaces plantados, sin git, y que no corran hooks ni la configuración de nadie, tampoco la del proyecto; qué conserva `uninstall.sh`; temas como nota: migración cortada, lo que escribe un capy anterior, adjuntos y una nota que no se puede leer. `measure_a_video_and_twenty_changes_of_text` (`--ignored`, con `CAPY_MEASURE=<MB>`) mide cuánto crece el repositorio. El panel: `control/MemoryPanel.svelte.test.js` y `memoryView.test.js` |
| Instalador y skills | `crates/capy-core/tests/{install_skills,uninstall,skills}.rs`, `app/src-tauri/src/update.rs` | `install.sh` y `uninstall.sh` reales en un `HOME` temporal, con un release local y programas falsos (`gh`, `curl`, `pgrep`) en `PATH`, sin red: enlaces, lo ajeno intacto, `--check`, opciones incompatibles y `package-skills.sh`. Cada comando de `capy ui` está en una sola skill (`capy-ui` o `capy-bus`), con un ejemplo que el analizador acepta. Nunca un `--purge` real: borraría una carpeta compartida de `/tmp` |
| Agentes | `crates/capy-agents` | Reglas contra pantallas reales (`tests/screens/<agente>-<estado>[-detalle].txt`: título y pantalla) y casos adversos; conversación con carpetas temporales |
| Protocolo | `crates/capy-proto` | Ida y vuelta de encode/decode; mensaje desconocido → `is_decode_error` |
| Daemon | `crates/capyd/tests/daemon.rs`, `crates/capy-host/src/daemon.rs` (tests) | `Spawn` → `Attach` → frame esperado; input que llega a la shell; cerrar el cliente y reconectar con el mismo contenido; eventos de sesión que llegan entre `Spawned`/`Attached` y `listen` se entregan al registrar el canal y no se pierden; `Agent` sin adjuntar no ocupa lugares tempranos ni deja sin cupo a sesiones nuevas, y al llegar al tope se desaloja la sesión más vieja |
| Agentes | `crates/capyd/src/agents.rs` (tests en el archivo) | `Tracker` con tiempos simulados; reconocimiento por `comm` y por script |
| Layout | `app/src/layout/model.test.js`, `workspace.test.js` | Auto-split, cerrar (colapsa el padre), intercambiar, mover entre pestañas y espacios, zoom, flotantes, serializar/`sanitize` |
| Keymap | `app/src/keymap/keymap.test.js` | Tecla física + contexto → comando; `keys.json` que reemplaza o desactiva |
| Git | `crates/capy-core/src/git.rs` (tests) + `app/src/git/*.test.js` | Parseo de `--porcelain=v2 -z`, stage por bloque, grafo |
| Archivos | `crates/capy-core/src/fs.rs`, `files.rs`, `backups.rs`, `state.rs` | Versión esperada, escritura atómica, topes, JSON corrupto → `.bak` |
| Comandos compartidos | `crates/capy-host/tests/{contract,dispatch}.rs` | Todo `invoke("…")` de la UI declarado una vez; `main.rs` sirve exactamente `DESKTOP_ONLY`; los comandos que no deben adelantarse son `ordered`; argumentos camelCase, errores tipados y respuestas binarias del despachador JSON |
| Memoria y bus sin ventana | `app/src-tauri/tests/headless.rs`, `crates/capy-core/src/space_memory/{place,serve}.rs` | `capy ui` y `capy mcp` contra un `capyd` real en carpetas temporales: identidad, invitados, otro Space, `listen` sin perder ni repetir, lo que necesita ventana y una carpeta sin permiso. Necesita `cargo build -p capyd` antes |
| Interfaz web | `crates/capy-web/tests/integration.rs`, `app/src/lib/{web-transport,platform}.test.js`, `app/src/commands/availability.test.js` | Token en el primer mensaje del WebSocket, `Origin`, cabeceras, `hello`; un comando por área; dos navegadores con vigilancias propias; reconexión con reenganche y backoff; comandos ocultos por feature. Requiere `cargo build -p capyd` antes de `cargo test -p capy-web` |
| Interfaz web en teléfonos | `app/src/lib/viewport.test.js`, `app/src/terminal/{ime,touch}.test.js` | Alto visible y teclado abierto en iOS y Android, rotación, tablet, pantalla dividida y zoom con dos dedos (`nextView`); composición, sugerencias, borrado, seleccionar todo, emoji y puntuación de iOS (`LiveInput`); teclas de la barra, modificadores de un solo uso y desplazamiento con el dedo. Son medidas y textos simulados, sin navegador |
| Paneles de navegador | `crates/capy-core/src/browser/` (tests), `crates/capy-web/tests/integration.rs`, `app/src/browser/*.test.js`, `app/src/editor/webLinks.test.js`, `app/src/lib/{links,webUrl}.test.js` | Qué hace cada enlace, diálogo «Abrir una página» y menú del panel; mensajes DevTools partidos o inválidos, navegador falso por pipes (imágenes, eventos, archivos, ocultar y descargar, caída), direcciones, perfiles y bloqueo, entrada, lista de paneles web, y qué se guarda o se retiene en los layouts. Contra un navegador real, a mano: `cargo test -p capy-core real_browser -- --ignored` donde haya uno instalado (el devcontainer no lo tiene). |
| Búsqueda e índice | `crates/capy-core/src/search.rs`, `index.rs` | Árboles temporales con `.gitignore`, topes, cancelación |
| Notas | `crates/capy-note/src/tests.rs`, `crates/capy-note/tests/fixtures.rs`, `app/src-tauri/src/notes.rs` (tests), `app/src-tauri/src/main.rs` (tests), `app/src/notes/capyHost.test.js` | Ida y vuelta del zip y fixtures golden byte a byte; bloqueos de seguridad (rutas, espacio, memoria, symlinks, cabeceras, token `drafts`); historial en memoria (checkpoint, salto, recorte, exportar y reimportar); permisos y escritura atómica de borradores; tope de la exportación remota. `CapyHost` con `invoke` simulado (confirmar antes de extraer, borradores y su migración, «Guardar como», historial y `historyError`, `openUrl`) y `CapyNotePanel` (sucio, `saveNow`, `discard`, arrastre). `main.rs`: guard de navegación. El modelo `doc.json ↔ DOM` y los componentes del editor se prueban en `../capynote/packages/editor` (`pnpm test` allí) |
| Íconos de la interfaz | `app/src/icons/*.test.js`, `app/src/plugins/kit.test.js`, `app/src/palette/palette.test.js`, `app/src/viewers/{PdfViewer,markdownExpand}.test.js`, `app/src/git/{CompareView,StashView}.test.js` | Catálogo de Tabler: nombres usados, dibujos compartidos con su motivo, trazo y licencia; `glyph` de plugins; que los botones sin texto tengan ícono, título y `aria-label`; y que no queden caracteres usados como íconos fuera de la lista permitida |
| i18n | `app/src/lib/i18n.test.js` | Cada `t("…")` tiene traducción, las cadenas del editor de carpinote enrutadas por `CapyHost` están en `en.js` y los placeholders coinciden |
| Imports | `app/src/imports.test.js` | Ningún import relativo en `app/src` (solo alias `@/`, `@assets/`, `@plugins/`) |
| Plugins | `crates/capy-host/src/plugins.rs` (tests), `crates/capy-host/tests/dispatch.rs`, `crates/capy-web/tests/integration.rs`, `app/src/plugins/{plugins,url}.test.js` | Permisos aplicados por comando; muestreos por cliente que llegan al que los pidió y se borran al irse; `/capy-plugin/<clave>/` solo con la clave del `hello`; íconos por nombre; rutas que no escapan de la carpeta (también codificadas); manifiestos incluidos válidos (con sus sprites y SVG vivos); parsers; `pluginPets` |
| Mascotas | `app/src/pets/pets.test.js` | Validación de `contributes.pets` y `contributes.tiles`, máquina de estados con `rng` fijo, pisos, caídas, saltos, escalones, vuelo y plataformas, comida, mundo de tiles, estructuras, deshacer, instancias. Además, que `skills/pet-creator` valide con los mismos límites, que `compose.mjs` genere un sheet válido y que los SVG vivos incluidos tengan el tamaño del frame, sin scripts ni referencias externas y con la primera pose en cada parte |
| Skill `capy-move-to-machine` | `app/src/agents/move-skill.{plan,send,back,keep,web,hostile,ssh}.test.js` | Ida y vuelta entre dos `HOME` temporales con un `ssh` y agentes simulados: estado de git idéntico, destino no apto, aprobación, respaldos, cambios en los dos lados, cortes a mitad, un destino que devuelve datos manipulados, y `capy-web` en el destino (instalar, arrancar, detener, puerto ocupado, el que ya corría allí, conversación que no se puede reanudar). `ssh` repite el viaje con un `sshd` real si está instalado. Los CLI reales y dos equipos distintos se prueban a mano |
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
