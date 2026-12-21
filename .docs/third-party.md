# Lo que capy toma de otros proyectos

Inventario de recursos, código y formatos que vienen de afuera: de dónde salen, cómo entran al repo, su licencia y cómo se actualizan. Al agregar, copiar o actualizar algo de otro proyecto, se actualiza este documento en el mismo commit.

## 1. Material Icon Theme

Íconos de archivos y carpetas con **el mismo mapeo que la extensión de VS Code** (D14, criterio 12 de [product.md](product.md#4-criterios-de-aceptación-de-la-v1)).

| | |
| --- | --- |
| Origen | Paquete npm [`material-icon-theme`](https://github.com/material-extensions/vscode-material-icon-theme) (la misma extensión de VS Code), fijado en `app/package.json` (`5.40.0`, `devDependencies`) |
| Licencia | MIT. `icons.mjs` copia su `LICENSE` a `app/public/icons/LICENSE`, que viaja con la app |
| Cómo entra | `app/scripts/icons.mjs` (corre en `pnpm build` vía `prebuild`, o con `pnpm icons`): copia los SVG de `node_modules/material-icon-theme/icons/` a `app/public/icons/` y genera `manifest.json` a partir de `dist/material-icons.json` |
| En git | **No.** `app/public/icons/*` está en `.gitignore` salvo los íconos propios |
| Resolución | `manifest.json` resuelve como VS Code: nombre de archivo → extensión más larga → id de lenguaje. Las extensiones que el tema mapea por id de lenguaje se traducen con `LANGUAGE_BY_EXTENSION`, una copia de las asociaciones de lenguajes de VS Code dentro de `icons.mjs`. Código en `app/src/icons/resolve.js` e `icons.js` |
| Íconos propios | `app/public/icons/antigravity.svg` y `capynote.svg` (en git). Ganan ante un nombre repetido y `icons.mjs` nunca los borra. `.capynote` usa `capynote` |
| Uso | Explorador, pestañas, git, búsqueda, paleta, y el ícono elegible de cada espacio |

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
| `app/src/notes/NotePanel.svelte`, `doc.js`, `dom.js`, `editing.js` (histórico de capy) | `../capynote/packages/editor` | El editor de notas es ahora el paquete de capynote consumido por `CapyNotePanel`/`CapyHost`; los archivos viejos se eliminaron de capy | MIT, mismo autor (D51) |

## 4. Formatos y ecosistemas compatibles

| Formato | De dónde | Cómo lo usa capy |
| --- | --- | --- |
| Temas de color de VS Code (JSON) | Extensiones instaladas del usuario en `~/.vscode/extensions`, VSCodium, Cursor, Windsurf, más `~/.config/capy/themes/` | Se leen en tiempo de ejecución (`capy-core::theme`); **no se incluye ningún tema en el repo** |
| Colores SCM de VS Code | VS Code | Colores de las secciones de git |
| Atajos y comportamiento de VS Code | VS Code | `Ctrl+P`, ``Ctrl+` ``, hot exit, «Abrir en VS Code» (`code`) |

## 5. Dependencias principales

Las versiones exactas están en `app/package.json`, `app/pnpm-lock.yaml`, los `Cargo.toml` y `Cargo.lock`. Esta tabla lista las que definen la arquitectura y sus licencias.

| Dependencia | Licencia | Para qué |
| --- | --- | --- |
| Tauri v2 (`tauri`, `tauri-plugin-clipboard-manager`, `tauri-plugin-dialog`) | MIT / Apache-2.0 | Proceso UI y WebView (D1) |
| Svelte 5, Vite, Vitest, happy-dom | MIT | Frontend y tests |
| CodeMirror 6 (`codemirror`, `@codemirror/*`, `@lezer/highlight`) | MIT | Editor y diff (`@codemirror/merge`) |
| `@replit/codemirror-vim` | MIT | Modo vim opcional |
| `marked` | MIT | Visor de Markdown local |
| `github-markdown-css` | MIT | Hoja de estilos oficial de GitHub para la vista previa con la API de GitHub (cargada bajo demanda) |
| `mermaid` | MIT | Diagramas Mermaid en el visor de Markdown (cargado bajo demanda) |
| `pdfjs-dist` | Apache-2.0 | Visor de PDF (cargado bajo demanda) |
| [`qrcode-generator`](https://github.com/kazuhikoarase/qrcode-generator) (Kazuhiko Arase) | MIT | Código QR de la URL de `capy-web` en el diálogo del globo (`app/src/lib/qr.js`). Se actualiza cambiando la versión en `app/package.json` (`pnpm install`) y corriendo `app/src/lib/qr.test.js` |
| `alacritty_terminal` | Apache-2.0 | Emulación de terminal (D2) |
| `portable-pty` | MIT | PTY en `capyd` |
| `postcard`, `serde` | MIT / Apache-2.0 | Protocolo del daemon |
| `ignore`, `grep-searcher`, `grep-regex`, `grep-matcher` (ripgrep) | Unlicense / MIT | Búsqueda e índice (D18) |
| `nucleo-matcher` | MPL-2.0 | Búsqueda difusa de archivos |
| `capynote` (`capynote-core`, `capynote-history`, `packages/editor`, `packages/core-wasm`; mismo autor) | MIT | Núcleo del formato `.capynote` (zip, límites, compatibilidad, estimación de memoria y forma del historial), historial git nativo en memoria, bindings WASM y editor Svelte reutilizable (`NoteEditor`, modelo `doc.json ↔ note.md`, tablas, tema `--cn-*`). Crate por ruta relativa temporal `../capynote/crates/...` y paquetes JS por `link:../../capynote/packages/{editor,core-wasm}` desde `app/package.json` hasta que exista un tag de git (D51); se compilan con `pnpm -r build` en capynote antes de `pnpm build` en capy. Los fixtures de `crates/capy-note/tests/fixtures/` son el corpus golden generado desde capy y compartido con `capynote-core` (MIT). La revisión consumida en CI está registrada en `.capynote-rev` |
| `gix-hash`, `gix-object`, `gix-pack`, `gix-zlib` | MIT OR Apache-2.0 | Objetos, packs, hashes y deflate del historial nativo en `capynote-history` (sin el crate `gix` ni el CLI `git`) |
| Transitivas de gitoxide (`gix-*`, `bstr`, `faster-hex`, `fastrand`, `getrandom`, `jiff`, `jiff-core`, `libc`, `lock_api`, `memmap2`, `parking_lot`, `parking_lot_core`, `prodash`, `regex-automata`, `scopeguard`, `sha1dc`, `smallvec`, `tinyvec`, `unicode-normalization`, `zlib-rs`) | Mayoría MIT OR Apache-2.0; `faster-hex`, `prodash` y `parking_lot*`/`lock_api` según su manifiesto (MIT o MIT OR Apache-2.0), `jiff*` Unlicense OR MIT, `tinyvec` Zlib OR Apache-2.0 OR MIT, `unicode-normalization` (MIT OR Apache-2.0) AND Unicode-3.0, `zlib-rs` Zlib | Dependencias del historial nativo de `capynote-history`; versiones fijadas en `Cargo.lock` |
| `zip` | MIT | Archivo `.capynote` en `capynote-core` (y dependencia de `capy-note` para extraer assets en streaming y para los tests) |
| `notify` | CC0-1.0 | Watchers de archivos y config |
| `trash` | MIT | Mover a la papelera |
| `notify-rust` | MIT / Apache-2.0 | Notificaciones de escritorio |
| `x11rb` | MIT / Apache-2.0 | `_NET_ACTIVE_WINDOW` para `--focus` |
| `include_dir` | MIT | Plugins incluidos en el binario |
| `png` | MIT / Apache-2.0 | Codificar imágenes del portapapeles pegadas en espacios SSH |
| `tungstenite` | MIT / Apache-2.0 | WebSocket de `capy-web` |
| `getrandom` | MIT / Apache-2.0 | Token de sesión de `capy-web` |

## 6. Herramientas externas que capy invoca

No se incluyen; se usan si están instaladas: `git` (D11), `gh`, `docker`, `node` (plugin `ai-usage`), `claude` y `agy` (cuota de IA), `code` (abrir en VS Code), `curl` y `sha256sum` (actualizaciones; `curl` también comprueba los túneles de `capy-web` y consulta las zonas en la API de Cloudflare), navegadores Chromium (lanzador web), GStreamer (reproducir medios en notas), `tailscale` y `cloudflared` (acceso remoto a `capy-web`, D47; capy no guarda sus credenciales; el túnel rápido con correos necesita `cloudflared` 2026.9.2 o posterior por `--allowed-mail`) y un servicio de llavero compatible con freedesktop Secret Service, como GNOME Keyring o KWallet (configuración de Cloudflare, D47; capy lo usa por D-Bus con el crate `dbus`, que ya venía como dependencia de `tao`).
