# Convenciones de código

Se aplican los principios de `hbc-code-design`: código autoexplicativo, nombres claros, flujo plano con *guard clauses* (máximo 2 niveles de anidación), composición antes que herencia, sin optimizaciones prematuras ni abstracciones de más. Abajo, cómo se traducen en este repo.

## 1. Capas

| Capa | Qué va | Qué no va |
| --- | --- | --- |
| `crates/capy-*` | Lógica de dominio y de sistema con sus tests: formato de notas, git, búsqueda, índice, config, estado, emulador, protocolo | Tauri, estado de la UI |
| `crates/capy-host` | Comandos compartidos por escritorio y `capy-web`: una línea en `host_commands!` y un cuerpo fino en `cmd.rs` o `cmd/<área>.rs` (D42) | Lógica de negocio (va a `capy-core`/`capy-rpc`); comandos que solo tienen sentido en el escritorio |
| `app/src-tauri/src/*.rs` | Comandos **solo de escritorio** (`#[tauri::command]` finos, listados en `DESKTOP_ONLY`) y el adaptador `host.rs` | Comandos que también sirven en `capy-web` (van a `capy-host`); lógica que merezca un test |
| `app/src/**/<módulo>.js` | Lógica pura de la UI (layout, keymap, paleta, git, notas, visores) con `<módulo>.test.js` al lado | Acceso a Tauri o al DOM global cuando se puede evitar |
| `app/src/**/*.svelte` | Vistas: estado local, eventos, `invoke` | Reglas de negocio (van al módulo puro) |
| `plugins/<id>/` | Solo la API `capy` y el ui-kit | Imports de `app/src` (el plugin se carga por `capy-plugin://`) |

Ejemplos del repo: `layout/model.js` (árbol puro) ↔ `LayoutView.svelte` (vista); `capy-core::git` (parseo y comandos) ↔ `crates/capy-host/src/cmd/git.rs` (adaptador); `docker-monitor/parse.js` (puro) ↔ `index.js` (vista).

## 2. Rust

- Errores hacia la UI: `Result<T, String>` con el mensaje en español (la UI lo muestra tal cual).
- Nada de `unwrap()` en caminos que dependan de entrada externa; un `Mutex` envenenado se recupera (`unwrap_or_else(|e| e.into_inner())`).
- Escrituras de archivos del usuario o de estado: atómicas (`capy_core::state::write_atomic`).
- Procesos: `Command` con `argv`, nunca `sh -c`; limpiar el entorno con `scrub_agent_markers`.
- Topes explícitos como `const` con nombre (`MAX_PATHS`, `MAX_MATCHES`, `MAX_WATCHED_DIRS`) cerca de su uso.
- Comentarios `//!` y `///` solo para el *por qué* o un contrato no obvio.

## 3. Frontend

- **Svelte 5** con runes (`$state`, `$derived`, `$props`).
- **Imports:** dentro de `app/src` todo import usa un alias absoluto, nunca rutas relativas `./` o `../`, y siempre con la extensión del archivo:
  - `@/` → `app/src/` (`import { t } from "@/lib/i18n.js"`).
  - `@assets/` → `assets/` (`import logo from "@assets/capy.svg?url"`).
  - `@plugins/` → `plugins/` (solo los tests de parsers de plugins).

  Los alias se definen en `app/vite.config.js` (Vitest los hereda) y en `app/jsconfig.json` (para el editor). `app/src/imports.test.js` falla si aparece un import relativo. Los plugins en `plugins/` no usan alias: se cargan por `capy-plugin://` e importan sus propios módulos con `./`.
- Textos visibles: siempre `t("…")` con literal ([i18n.md](i18n.md)).
- Estilos: solo tokens de `theme.css` ([design.md](design.md)).
- Timers: se limpian al desmontar y no corren con la ventana oculta.
- Binarios por IPC: bytes crudos (`ArrayBuffer`, `Channel`), nunca base64 en JSON.
- Tauri solo detrás de `@/lib/ipc.js` (`invoke`, `Channel`, `listen`), `@/lib/clipboard.js` y `@/lib/window.js`: el resto de `app/src` no importa `@tauri-apps/*`, así la misma UI corre en `capy-web` ([web.md §1](web.md#1-piezas)).

## 4. Nombres e idiomas

| Qué | Idioma |
| --- | --- |
| Código, identificadores, comentarios, logs (`eprintln!`), commits, `README.md`, `AGENTS.md`, skills y subagentes | Inglés |
| Mensajes de error al usuario desde Rust | Español |
| Textos de la UI | Español como clave, inglés en `locales/en.js` |
| `.docs/`, `README.es.md`, conversación | Español neutro, sin voseo ni regionalismos |

Términos de dominio con el nombre del glosario ([context.md](context.md)): `space`, `tab`, `panel`, `session`, `agent`, `note`, `chip`.

## 5. Git

- Conventional Commits con alcance: `feat(notes): …`, `fix(terminal): …`, `docs(readme): …`, `ci: …`, `refactor`, `test`, `build`, `style`. El asunto en inglés y en presente; el cuerpo explica el *por qué*.
- Commits atómicos: código, tests y documentación afectada en el mismo commit.
- El repo es público: nunca datos personales ni rutas del equipo del autor.

## 6. Agregar una entidad o capacidad

Seguir el skill de acción correspondiente en `.agents/skills/` (ver la tabla de `AGENTS.md`).
