# Plugins

Plugins **de confianza** (solo propios, D5): módulos ES con un manifiesto cuyos permisos se aplican en Rust. Hoy solo aportan **secciones del sidebar**; por eso las notas son un panel nativo (D21).

## 1. Carga

- **Incluidos:** `plugins/<id>/` en el repo, embebidos en el binario con `include_dir!` y escritos en `$XDG_STATE_HOME/capy/plugins/` en cada arranque (solo los archivos que cambiaron). Así pueden traer scripts auxiliares (como `ai-usage/collect.mjs`).
  - **Consecuencia:** hay que correr `pnpm build` antes de `cargo build`, y un archivo de plugin modificado por un test queda horneado en el binario.
- **Del usuario:** `~/.config/capy/plugins/<id>/`. Reemplazan a un incluido con el mismo id.
- **Desactivar:** `"plugins.disabled": ["docker-monitor"]` en `settings.json`.
- El id solo admite `[a-z0-9-]`, hasta 64 caracteres, y **debe coincidir con el nombre de la carpeta**; si no, el plugin se ignora.
- Los archivos se sirven por `capy-plugin://<id>/<ruta>`; `..`, rutas absolutas y cualquier escape de la carpeta se rechazan (`inside()`). `capy-plugin://_appicon/<programa>` sirve el ícono de escritorio de un programa.

## 2. Manifiesto (`plugin.json`)

```json
{
  "id": "docker-monitor",
  "name": "Docker",
  "version": "1.0.0",
  "main": "index.js",
  "order": 30,
  "permissions": ["exec:docker", "terminal"],
  "contributes": { "sidebar": [{ "id": "docker", "title": "Docker" }] }
}
```

`order` ordena las secciones (menor primero, 100 por defecto). `main` es `index.js` por defecto.

| Permiso | Habilita | Dónde se verifica |
| --- | --- | --- |
| `exec:<programa>` | `capy.exec(argv)` cuando el basename de `argv[0]` es `<programa>`. En un plugin incluido, `<programa>` va también en `OPTIONAL` de `install.sh` | Rust, `plugin_exec` |
| `system` | `capy.system.snapshot()`, `capy.system.ports()` e íconos de programas | Rust, `sys_snapshot` / `sys_ports` |
| `terminal` | `capy.terminal.open({ argv, cwd, name })` | JS, `host.js` |

## 3. API `capy`

Cada sección exporta `mount(section, el, capy)` y devuelve una función de limpieza. Construida en `app/src/plugins/host.js`:

| Miembro | Qué hace |
| --- | --- |
| `id`, `dir`, `lang`, `t(es, en)` | Identidad, carpeta, idioma de la UI y elección de texto propio del plugin ([i18n.md §3](i18n.md#3-plugins)). |
| `exec(argv, { cwd })` | Corre un programa **sin shell**, con tope de 60 s y 4 MB de salida. Resuelve el programa también en `~/.local/bin`, `~/.cargo/bin`, nvm y fnm, porque un lanzador de escritorio tiene un `PATH` corto. |
| `system.snapshot()`, `system.ports()` | Muestras de `capy-core::sysinfo` (CPU, PSS por app, puertos). |
| `terminal.open(...)` | Abre una terminal con `argv` citado para la shell (`shellQuote`). |
| `openUrl`, `openWebLauncher` | Abrir links en el navegador o con el lanzador web. |
| `notice`, `confirm` | Avisos y confirmaciones de la app. |
| `every(ms, fn)` | Timer (mínimo 500 ms) que **no corre con la ventana oculta** y se limpia solo al desmontar. |
| `storage.get/set` | `localStorage` con prefijo del plugin, máximo 64 KB por clave. |
| `events.on/emit` | Bus compartido entre plugins. |
| `section.setBadge`, `setActions`, `mode`, `onMode` | Encabezado de la sección y modo `full` / `compact` (plegada, una línea) / `rail` (sidebar de íconos). |
| `kit` | ui-kit DOM (`h`, `render`, `row`, `meter`, `chip`, `tabs`, `sparkline`, `fmtBytes`…) con `kit.css` sobre los tokens de [design.md](design.md). |

## 4. Reglas de recursos

- Todas las cachés tienen tope.
- Sin timers mientras la sección está oculta: usar `capy.every`, nunca `setInterval` directo.
- Una sección se desmonta cuando la barra se oculta; la función devuelta por `mount` debe soltar todo.
- El trabajo pesado va en un proceso aparte (ejemplo: `ai-usage` corre `collect.mjs` con `node` para que logs de cientos de MB nunca entren al heap de la UI).
- La lógica de parseo va en un módulo puro con tests (ejemplo: `plugins/docker-monitor/parse.js`, probado en `app/src/plugins/plugins.test.js`).

## 5. Plugins incluidos

| Plugin | Permisos | Fuente de datos |
| --- | --- | --- |
| `system-monitor` | `system` | `/proc` vía `capy-core::sysinfo` (PSS por app agrupada por proceso padre). |
| `ports-monitor` | `system` | Sockets en escucha de `/proc/net` con su programa dueño. |
| `docker-monitor` | `exec:docker`, `terminal` | `docker ps` / `docker stats` en JSON; logs y shell en una terminal. |
| `ai-usage` | `exec:node` | `claude -p /usage` y `agy -p /usage` (sin gastar tokens) más logs locales, cada 5 min. |
