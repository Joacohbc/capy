# Lo que capy toma de otros proyectos

Inventario de recursos, código y formatos que vienen de afuera: de dónde salen, cómo entran al repo, su licencia y cómo se actualizan. Al copiar, incluir o adaptar algo de otro proyecto, o al delegarle una tarea a una librería nueva, se actualiza este documento en el mismo commit.

## 1. Material Icon Theme

Íconos de archivos y carpetas con **el mismo mapeo que la extensión de VS Code** (D14, criterio 12 de [product.md](product.md#4-criterios-de-aceptación-de-la-v1)).

| | |
| --- | --- |
| Origen | Paquete npm [`material-icon-theme`](https://github.com/material-extensions/vscode-material-icon-theme) (la misma extensión de VS Code), fijado en `app/package.json` (`5.40.0`, `devDependencies`) |
| Licencia | MIT. `icons.mjs` copia su `LICENSE` a `app/public/icons/LICENSE`, que viaja con la app |
| Cómo entra | `app/scripts/icons.mjs` (corre en `pnpm build` vía `prebuild`, o con `pnpm icons`): copia los SVG de `node_modules/material-icon-theme/icons/` a `app/public/icons/` y genera `manifest.json` a partir de `dist/material-icons.json` |
| En git | **No.** `app/public/icons/*` está en `.gitignore` salvo los íconos propios |
| Resolución | `manifest.json` resuelve como VS Code: nombre de archivo → extensión más larga → id de lenguaje. Las extensiones que el tema mapea por id de lenguaje se traducen con `LANGUAGE_BY_EXTENSION`, una copia de las asociaciones de lenguajes de VS Code dentro de `icons.mjs`. Código en `app/src/icons/resolve.js` e `icons.js` |
| Íconos propios | `app/public/icons/antigravity.svg` y `capynote.svg` (en git). Ganan ante un nombre repetido y `icons.mjs` nunca los borra. `.carpi` y `.capynote` usan `capynote` |
| Uso | Archivos y carpetas en todas las vistas, logos de programas y agentes, y el ícono elegible de cada espacio |

**Actualizar:** cambiar la versión en `app/package.json`, `pnpm install`, `pnpm build`, correr `app/src/icons/icons.test.js` y revisar el explorador. Si el paquete cambia la estructura de `material-icons.json`, ajustar `icons.mjs`.

## 2. Recursos incluidos en el repo

| Recurso | Origen | Licencia | Dónde |
| --- | --- | --- | --- |
| Monaspace (Argon, Krypton, Neon, Radon, Xenon) con el parche Nerd Font («Monaspice»), Regular y Bold | [githubnext/monaspace](https://github.com/githubnext/monaspace) parcheada por [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts) | SIL OFL 1.1 (`assets/fonts/Monaspace-LICENSE`) | `assets/fonts/Monaspice*NerdFontMono-*.woff2` |
| FiraCode Nerd Font Mono, Regular y Bold | [tonsky/FiraCode](https://github.com/tonsky/FiraCode) parcheada por Nerd Fonts | SIL OFL 1.1 (`assets/fonts/FiraCodeNerdFont-LICENSE`) | `assets/fonts/FiraCodeNerdFontMono-*.woff2` |
| Inter Variable | npm `@fontsource-variable/inter` | SIL OFL 1.1 | Importada en `app/src/main.js`; respaldo de `--font-ui` |

Las fuentes se declaran con `@font-face` en `app/src/theme.css` (primero `local()`, después el woff2) y se listan en `BUNDLED_FONTS` (`app/src/lib/settings.js`). Para agregar una: woff2 + licencia en `assets/fonts/`, `@font-face`, `BUNDLED_FONTS` y esta tabla.

El logo de capy y los íconos de la app (`assets/capy.svg`, `assets/capy-testing.svg`, `assets/app-icons/`) son propios.

## 3. Código adaptado de otros proyectos

| Archivo de capy | Origen | Qué se tomó | Regla |
| --- | --- | --- | --- |
| `LANGUAGE_BY_EXTENSION` en `app/scripts/icons.mjs` | Asociaciones de lenguajes de VS Code | Mapa extensión → id de lenguaje | Ver §1 |
| `rules` de `assets/agents/*.json` | [Herdr](https://github.com/herdrdev/herdr), `distribution/agent-detection/*.toml` (commit `fc0f99a`), Apache-2.0 | La idea de reglas con prioridad y región, y parte de los textos y expresiones de cada agente. Modificado: otro formato, menos reglas, textos comprobados con capturas propias | Al cambiar una regla, agregar una captura real de la versión instalada y actualizar `rulesVersion` |

## 4. Formatos y ecosistemas compatibles

| Formato | De dónde | Cómo lo usa capy |
| --- | --- | --- |
| Temas de color de VS Code (JSON) | Extensiones instaladas del usuario en `~/.vscode/extensions`, VSCodium, Cursor, Windsurf, más `~/.config/capy/themes/` | Se leen en tiempo de ejecución (`capy-core::theme`); **no se incluye ningún tema en el repo** |
| Colores SCM de VS Code | VS Code | Colores de las secciones de git |
| Atajos y comportamiento de VS Code | VS Code | `Ctrl+P`, ``Ctrl+` ``, hot exit, «Abrir en VS Code» (`code`) |

## 5. Librerías con una tarea concreta

Solo las librerías a las que capy les delega un trabajo. No se listan el framework (D1 en [architecture.md §5](architecture.md#5-decisiones-d1dn)), las herramientas de compilación y prueba, las librerías de uso general ni las dependencias de otras dependencias: para eso están `app/package.json`, `app/pnpm-lock.yaml`, los `Cargo.toml` y `Cargo.lock`. La versión es la del archivo de bloqueo. Tauri v2 (MIT / Apache-2.0) y Svelte 5 (MIT) también viajan con la app.

| Tarea | Librería | Versión | Licencia | Dónde se usa | Condiciones |
| --- | --- | --- | --- | --- | --- |
| Emular la terminal | `alacritty_terminal` | 0.26.0 | Apache-2.0 | `crates/capy-term` | D2 |
| Evaluar las expresiones de las reglas de estado | `regex-lite` | 0.1 | MIT / Apache-2.0 | `crates/capy-agents/src/rules.rs` | Sin clases Unicode: los rangos se escriben con `\x{…}` |
| Abrir las PTY | `portable-pty` | 0.9.0 | MIT | `crates/capyd/src/session.rs` | — |
| Codificar los protocolos del daemon y del worker | `postcard` | 1.2.0 | MIT / Apache-2.0 | `crates/capy-proto`, `crates/capy-rpc` | Un cambio de codificación exige subir la versión del protocolo ([daemon.md §2](daemon.md#2-framing-y-versionado)) |
| Buscar en archivos y recorrer carpetas respetando `.gitignore` | `grep-searcher`, `grep-regex`, `grep-matcher`, `ignore` (ripgrep) | 0.1.18, 0.1.15, 0.1.10, 0.4.35 | Unlicense / MIT | `crates/capy-core/src/{search,index,git}.rs` | D18 |
| Búsqueda difusa de archivos | `nucleo-matcher` | 0.3.1 | MPL-2.0 | `crates/capy-core/src/index.rs` | La MPL obliga a publicar los cambios que se hagan a sus archivos; capy lo usa sin modificar |
| Vigilar archivos y configuración | `notify` | 9.0.0 | CC0-1.0 | `crates/capy-core/src/{fs,config}.rs`, `crates/capy-web/src/state.rs`, `app/src-tauri/src/main.rs` | — |
| Mover a la papelera | `trash` | 5.4.0 | MIT | `crates/capy-core/src/{fs,git}.rs` | — |
| Decodificar las imágenes de los paneles de navegador (llegan en base64 dentro del JSON de DevTools), y las claves de los avisos al teléfono | `base64` | 0.22.1 | MIT / Apache-2.0 | `crates/capy-core/src/{browser/tab,push}.rs` | — |
| Codificar imágenes pegadas en espacios SSH | `png` | 0.18.1 | MIT / Apache-2.0 | `crates/capy-core/src/paste.rs` | — |
| Embeber los plugins en el binario | `include_dir` | 0.7.4 | MIT | `crates/capy-host/src/plugins.rs` | — |
| WebSocket de `capy-web` | `tungstenite` | 0.24.0 | MIT / Apache-2.0 | `crates/capy-web/src/server.rs` | — |
| Hash del token de cada navegador vinculado | `sha2` | 0.11.3 | MIT / Apache-2.0 | `crates/capy-core/src/web_devices.rs` | — |
| Cifrar y firmar los avisos para el teléfono | `p256`, `hkdf`, `aes-gcm` (RustCrypto) | 0.14.0, 0.13.0, 0.11.1 | MIT / Apache-2.0 | `crates/capy-core/src/push.rs` | El ejemplo del RFC 8291 es un test |
| Token de sesión de `capy-web` | `getrandom` | 0.2.17 | MIT / Apache-2.0 | `crates/capy-web/src/auth.rs` | — |
| Notificaciones de escritorio | `notify-rust` | 4.19.0 | MIT / Apache-2.0 | `app/src-tauri/src/terminal.rs` | — |
| Traer la ventana al frente en X11 (`--focus`) | `x11rb` | 0.13.2 | MIT / Apache-2.0 | `app/src-tauri/src/focus.rs` | — |
| Parte viva de los tableros (D69) | `webkit2gtk`, `javascriptcore-rs`, `gtk`, `gdk`, `glib`, `gio` | 3.0.0, 2.0.0, 0.19.0, 0.19.0, 0.22.11, 0.22.11 | MIT | `app/src-tauri/src/board.rs` | WebKitGTK es del sistema (LGPL-2.1 / BSD-2-Clause). Ya venían con `tauri` |
| Guardar la configuración de Cloudflare en el llavero | `dbus` | 0.9.12 | MIT / Apache-2.0 | `app/src-tauri/src/secrets.rs` | Necesita un servicio Secret Service en el equipo (D47). Ya venía con `tao` |
| Portapapeles y diálogos de archivo | `tauri-plugin-clipboard-manager`, `tauri-plugin-dialog` | 2.5.0, 2.9.0 (paquete JS `@tauri-apps/plugin-dialog`: 2.8.4) | MIT / Apache-2.0 | `app/src/lib/{clipboard,window}.js` | — |
| Formato, historial y editor de notas `.carpi` | carpinote: `carpinote-core`, `carpinote-history`, `packages/editor`, `packages/core-wasm` (mismo autor) | Commit de `.capynote-rev` | MIT | `crates/capy-note`, `crates/capy-core` (temas de la memoria), `app/src/notes/` | Ruta relativa temporal a `../capynote` (D51), que se compila antes que capy ([dev-environment.md §3](dev-environment.md#3-compilar)). El editor trae Excalidraw, su propia versión de Mermaid y React, que capy no usa en ninguna otra parte (MIT), y `mediabunny` 1.66.8 para editar videos (MPL-2.0, sin modificar; su código está en [su repositorio](https://github.com/Vanilagy/mediabunny)). Sus íconos son de Tabler (MIT), como los de capy. Excalidraw añade fuentes que capy distribuye en `app/dist/assets/`: Excalifont, Virgil, Nunito, Lilita One, Assistant y Cascadia Code (SIL OFL 1.1) y Comic Shanns (MIT); autores en el `.docs/third-party.md` de carpinote. El historial usa los crates de gitoxide (`gix-*`, MIT / Apache-2.0), que suman las licencias Unicode-3.0 (`unicode-normalization`) y Zlib (`zlib-rs`). Los fixtures de `crates/capy-note/tests/fixtures/` son el corpus golden compartido con `carpinote-core` |
| Extraer adjuntos de notas en streaming | `zip` | 2.6.1 | MIT | `crates/capy-note/src/archive.rs`, `crates/capy-core/src/space_memory/note.rs` | La misma que usa `carpinote-core` |
| Editor de código y diff | CodeMirror 6 (`codemirror`, `@codemirror/*`, `@lezer/highlight`) | 6.x | MIT | `app/src/editor/`, `app/src/git/`, `app/src/viewers/codeHighlight.js` | D1, D9 |
| Modo vim | `@replit/codemirror-vim` | 6.4.0 | MIT | `app/src/editor/EditorPanel.svelte` | Opcional |
| Convertir Markdown | `marked` | 15.0.12 | MIT | `app/src/viewers/markdown.js` | Su salida pasa siempre por `sanitizeHtml` ([security.md §3](security.md#3-contenido-no-confiable)) |
| Estilos de la vista previa de GitHub | `github-markdown-css` | 5.9.0 | MIT | `app/src/viewers/MarkdownViewer.svelte` | Se carga bajo demanda (D38) |
| Dibujar diagramas en Markdown | `mermaid` | 12.4.0 | MIT | `app/src/viewers/` | Se carga bajo demanda |
| Leer PDF | `pdfjs-dist` | 4.10.38 | Apache-2.0 | `app/src/viewers/PdfViewer.svelte` | Se carga bajo demanda, con `isEvalSupported: false` |
| Código QR de la URL de `capy-web` | [`qrcode-generator`](https://github.com/kazuhikoarase/qrcode-generator) (Kazuhiko Arase) | 2.0.4 | MIT | `app/src/lib/qr.js` | — |
| Leer un QR con la cámara | [`qr`](https://github.com/paulmillr/qr) (Paul Miller) | 0.7.2 | MIT / Apache-2.0 | `app/src/lib/qrScan.js` | Solo `qr/decode.js`, que se carga al pulsar **Escanear QR** |

**Actualizar o agregar una:** skill `capy-best-practices`.

## 6. Herramientas externas que capy invoca

No se incluyen; se usan si están instaladas: `git` (D11), `gh`, `docker`, `node` (plugin `ai-usage`), `claude` y `agy` (cuota de IA), `code` (abrir en VS Code), `curl` y `sha256sum` (actualizaciones; `curl` también comprueba los túneles de `capy-web` y consulta las zonas en la API de Cloudflare, y envía los avisos al servicio push del navegador), navegadores Chromium (abrir páginas en tu navegador y paneles de navegador, D61), GStreamer (reproducir medios en notas), `tailscale` y `cloudflared` (acceso remoto a `capy-web`, D47; capy no guarda sus credenciales; el túnel rápido con correos necesita `cloudflared` 2026.9.2 o posterior por `--allowed-mail`) y un servicio de llavero compatible con freedesktop Secret Service, como GNOME Keyring o KWallet (configuración de Cloudflare, D47; capy lo usa por D-Bus con el crate `dbus`, que ya venía como dependencia de `tao`).

## 7. Tabler Icons

| | |
| --- | --- |
| Qué aporta | Los íconos de la interfaz y los `glyph()` de los plugins |
| Origen | Paquete npm [`@tabler/icons`](https://github.com/tabler/tabler-icons), fijado en `app/package.json` (`3.65.0`, `devDependencies`) |
| Licencia | MIT. `icons.mjs` copia su `LICENSE` a `app/public/icons/TABLER-LICENSE`, que viaja con la app |
| Cómo entra | `app/src/icons/catalog.js` importa con `?raw` solo los SVG de contorno que se usan; el resto del paquete no llega al binario. Se quita el trazo de fondo y capy pone el grosor |

**Actualizar:** cambiar la versión, `pnpm install` y `pnpm test src/icons`, que falla si un archivo ya no existe o trae un relleno. Después, mirar los íconos a 12 y 14 px.
