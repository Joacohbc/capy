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
| Íconos propios | `app/public/icons/antigravity.svg` y `capynote.svg` (en git). Ganan ante un nombre repetido y `icons.mjs` nunca los borra. `.capynote` y `.hnote` usan `capynote` |
| Uso | Explorador, pestañas, git, búsqueda, paleta, y el ícono elegible de cada espacio |

**Actualizar:** cambiar la versión en `app/package.json`, `pnpm install`, `pnpm build`, correr `app/src/icons/icons.test.js` y revisar el explorador. Si el paquete cambia la estructura de `material-icons.json`, ajustar `icons.mjs`.

## 2. Recursos incluidos en el repo

| Recurso | Origen | Licencia | Dónde |
| --- | --- | --- | --- |
| Monaspace (Argon, Krypton, Neon, Radon, Xenon) con el parche Nerd Font («Monaspice»), Regular y Bold | [githubnext/monaspace](https://github.com/githubnext/monaspace) parcheada por [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts) | SIL OFL 1.1 (`assets/fonts/Monaspace-LICENSE`) | `assets/fonts/Monaspice*NerdFontMono-*.woff2` |
| FiraCode Nerd Font Mono, Regular y Bold | [tonsky/FiraCode](https://github.com/tonsky/FiraCode) parcheada por Nerd Fonts | SIL OFL 1.1 (`assets/fonts/FiraCodeNerdFont-LICENSE`) | `assets/fonts/FiraCodeNerdFontMono-*.woff2` |
| Inter Variable | npm `@fontsource-variable/inter` | SIL OFL 1.1 | Importada en `app/src/main.js`; respaldo de `--font-ui` |

Las fuentes se declaran con `@font-face` en `app/src/theme.css` (primero `local()`, después el woff2) y se listan en `BUNDLED_FONTS` (`app/src/lib/settings.js`). Para agregar una: woff2 + licencia en `assets/fonts/`, `@font-face`, `BUNDLED_FONTS` y esta tabla.

El logo de capy y los íconos de la app (`assets/capy.svg`, `assets/app-icons/`) son propios.

## 3. Código adaptado de otros proyectos

| Archivo de capy | Origen | Qué se tomó | Regla |
| --- | --- | --- | --- |
| `app/src/notes/doc.js` | Mod `rich-notes` de Herdr (del mismo autor) | Modelo del documento, markdown y dimensiones de imágenes. Agregados de capy: chips de video y audio (v4) | Mantener la salida de `note.md` idéntica byte a byte a la de Herdr para notas v3 (test en `notes.test.js`) |
| `app/src/notes/editing.js` | Mismo mod | Pares automáticos y markdown en línea | — |
| Stack de deshacer de notas (`NotePanel.svelte`) | `transactions.js` del mismo mod | Límites: 200 entradas, 4 MB, agrupación de 500 ms | — |
| Plugins `system-monitor`, `ports-monitor`, `docker-monitor`, `ai-usage` | Mods de Herdr del mismo autor, reescritos sobre la API `capy` | Funcionalidad y reglas de recursos (cachés con tope, sin timers ocultos) | Ver [plugins.md](plugins.md) |
| `bench/` | Prototipo previo de capy (Tauri + Svelte + terminal en Rust) | Bench en Xvfb y medición de PSS | — |
| `LANGUAGE_BY_EXTENSION` en `app/scripts/icons.mjs` | Asociaciones de lenguajes de VS Code | Mapa extensión → id de lenguaje | Ver §1 |

## 4. Formatos y ecosistemas compatibles

| Formato | De dónde | Cómo lo usa capy |
| --- | --- | --- |
| `.hnote` (zip v3) | Herdr | Se abre igual que un `.capynote`; los checkpoints `refs/herdr/tip` se importan como `refs/capy/tip` ([notes.md §1](notes.md#compatibilidad-con-herdr)) |
| Temas de color de VS Code (JSON) | Extensiones instaladas del usuario en `~/.vscode/extensions`, VSCodium, Cursor, Windsurf, más `~/.config/capy/themes/` | Se leen en tiempo de ejecución (`capy-core::theme`); **no se incluye ningún tema en el repo** |
| Colores SCM de VS Code | VS Code | Colores de las secciones de git |
| Atajos y comportamiento de VS Code | VS Code | `Ctrl+P`, hot exit, «Abrir en VS Code» (`code`) |

## 5. Dependencias principales

Las versiones exactas están en `app/package.json`, `app/pnpm-lock.yaml`, los `Cargo.toml` y `Cargo.lock`. Esta tabla lista las que definen la arquitectura y sus licencias.

| Dependencia | Licencia | Para qué |
| --- | --- | --- |
| Tauri v2 (`tauri`, `tauri-plugin-clipboard-manager`, `tauri-plugin-dialog`) | MIT / Apache-2.0 | Proceso UI y WebView (D1) |
| Svelte 5, Vite, Vitest, happy-dom | MIT | Frontend y tests |
| CodeMirror 6 (`codemirror`, `@codemirror/*`, `@lezer/highlight`) | MIT | Editor y diff (`@codemirror/merge`) |
| `@replit/codemirror-vim` | MIT | Modo vim opcional |
| `marked` | MIT | Visor de Markdown |
| `mermaid` | MIT | Diagramas Mermaid en el visor de Markdown (cargado bajo demanda) |
| `pdfjs-dist` | Apache-2.0 | Visor de PDF (cargado bajo demanda) |
| `alacritty_terminal` | Apache-2.0 | Emulación de terminal (D2) |
| `portable-pty` | MIT | PTY en `capyd` |
| `postcard`, `serde` | MIT / Apache-2.0 | Protocolo del daemon |
| `ignore`, `grep-searcher`, `grep-regex`, `grep-matcher` (ripgrep) | Unlicense / MIT | Búsqueda e índice (D18) |
| `nucleo-matcher` | MPL-2.0 | Búsqueda difusa de archivos |
| `zip` | MIT | Archivo `.capynote` |
| `notify` | CC0-1.0 | Watchers de archivos y config |
| `trash` | MIT | Mover a la papelera |
| `notify-rust` | MIT / Apache-2.0 | Notificaciones de escritorio |
| `x11rb` | MIT / Apache-2.0 | `_NET_ACTIVE_WINDOW` para `--focus` |
| `include_dir` | MIT | Plugins incluidos en el binario |
| `png` | MIT / Apache-2.0 | Codificar imágenes del portapapeles pegadas en espacios SSH |

## 6. Herramientas externas que capy invoca

No se incluyen; se usan si están instaladas: `git` (D11), `gh`, `docker`, `node` (plugin `ai-usage`), `claude` y `agy` (cuota de IA), `code` (abrir en VS Code), `curl` y `sha256sum` (actualizaciones), navegadores Chromium (lanzador web), GStreamer (reproducir medios en notas).
