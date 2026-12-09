# `capy-web`: la interfaz en un navegador

`capy-web` sirve la misma interfaz de capy a un navegador desde la máquina Linux donde corren las terminales (un PC, una Raspberry Pi). Sirve para retomar desde Windows, otra laptop o una tablet las terminales, agentes, archivos, editor, búsqueda y git que dejaste en esa máquina. Es un binario aparte, sin WebKitGTK, que se instala solo donde se quiera (D43). Nunca arranca solo: se lanza desde la consola (`capy-web`) o desde la app de escritorio (paleta -> «capy-web: abrir esta máquina en un navegador…», `app/src-tauri/src/webserve.rs`), que lo inicia como hijo (botón del globo en la barra o paleta), lee la URL con el token que imprime y lo detiene a pedido o al cerrarse (`PR_SET_PDEATHSIG`). Al recibir `SIGINT`/`SIGTERM`/`SIGHUP`, un hilo dedicado (`sigwait`) borra las subidas de esa ejecución y `state/web` (salvo `backups/` con copias de buffers sin guardar) antes de salir (`WebState::cleanup`). La pestaña del navegador usa el ícono de capy (`app/public/favicon.svg`).

## 1. Piezas

```mermaid
flowchart LR
  B["Navegador (app/dist)"] -- "HTTP + WebSocket /ws" --> W["capy-web"]
  W -- "capy_host::dispatch (D42)" --> H["capy-host"]
  H -- "capy-proto, un cliente por navegador" --> D["capyd"]
  H --> C["capy-core / capy-rpc (archivos, git, búsqueda)"]
```

- **Comandos:** `capy-web` no declara comandos propios. Recibe `{ type: "invoke", id, cmd, args, channels }` y lo pasa a `capy_host::dispatch`, la misma lista que usa el escritorio (D42). Lo que solo existe en el escritorio (`DESKTOP_ONLY`) responde error y la UI no lo ofrece (§3).
- **Orden:** los comandos `ordered` (entrada y tamaño de terminal, watches, backups, estado) de un navegador corren en una cola propia, en el orden enviado; el resto, en un pool fijo de 16 workers.
- **Binarios:** `term_frame` y `file_bytes` viajan como frames binarios `[id: u32 LE][bytes]`, nunca en base64.
- **Eventos:** los canales de un comando (`stream events`: salida de terminal, búsqueda, agentes) llegan como `{ type: "chan", id, data }`; los eventos de la app (`fs-changed`, `file-changed`, `git-changed`, `config-changed`) como `{ type: "event", event, payload }` a todos los navegadores.
- **Un cliente de `capyd` por navegador:** cada pestaña conectada abre su propia conexión a `capyd`, así el daemon la trata como otro cliente (D40): cada una recibe sus frames completos y el tamaño del PTY sigue a la última que escribió o cambió de tamaño. Al cerrar la pestaña se cierra esa conexión y el tamaño vuelve al de otro cliente.
- **Estado aparte, Spaces compartidos:** la lista de Spaces, la vista, el historial y los backups del navegador se guardan en `$XDG_STATE_HOME/capy/web/`, separados de los del escritorio. El layout de cada Space, en cambio, se sincroniza con el de la máquina (D45, igual que los Spaces SSH en D41): el navegador ve los Spaces del escritorio y al revés, y un navegador nuevo arranca con ellos. Las terminales son las mismas (las de `capyd`).
- **Terminales de otros clientes:** como el layout es propio, una terminal abierta en el escritorio no aparece sola. El botón `>_` junto al `+` de las pestañas (o «Terminal: abrir una sesión en curso…» en la paleta) lista las sesiones vivas de `capyd` sin panel en este layout (`app/src/terminal/sessions.js`) y abre la elegida con `term_attach`; la lista de agentes también muestra los agentes de esas sesiones («sin panel»). El botón rojo «Cerrar todas (N)» de ese selector (o «Terminal: cerrar las sesiones en curso sin panel…», `terminal.closeDetached`) las termina con `term_kill` tras una confirmación roja que cuenta terminales y agentes (`closeAllSummary`) y avisa que también cuentan las abiertas en otra ventana o en el navegador; al confirmar vuelve a pedir `term_list` y cierra solo las que se mostraron y siguen sin panel (`stillDetached`), en la máquina del Space activo. Vale igual en el escritorio.
- **Vigilancias por pestaña:** los watchers de carpetas, archivos abiertos y repos son compartidos, pero cada pestaña tiene su propio conjunto y el watcher sigue la unión (`SharedWatcher`); una pestaña no pisa las de otra, y al cerrarse se deja de vigilar lo que solo ella miraba. El `hello` se envía antes de que la pestaña reciba eventos.

## 2. Protocolo y reconexión

- Al abrir `/ws` (y recibir el token) el servidor manda `{ type: "hello", webProtocolVersion, features, pluginBase }`; `pluginBase` es `/capy-plugin/<clave>`, la ruta de los archivos de plugins. `WEB_PROTOCOL_VERSION` (hoy 1) cambia cuando cambian estos mensajes; si no coincide con el de la UI, la página se recarga una vez para traer la UI del servidor.
- La UI no se monta hasta recibir el `hello` (`transportReady()` en `app/src/main.js`).
- Si se corta el WebSocket, cada canal abierto recibe `{ kind: "disconnected" }` (la terminal muestra «Reconectando…») y el transporte reintenta con espera exponencial (250 ms → 5 s). Con el nuevo `hello`:
  - las terminales se vuelven a adjuntar (`term_attach` con el mismo canal) y reciben `reconnected` (o `gone` si la sesión ya no existe); el panel vuelve a anunciar su tamaño;
  - la lista de agentes se vuelve a suscribir;
  - se reenvía la última llamada de `fs_watch`, `file_watch`, `git_watch` y `agents_set` de cada host, y cada `plugin_watch` vivo (sin su `plugin_unwatch`), porque el servidor los pierde al cerrar la conexión o reiniciarse;
  - si el servidor se reinició, la clave de `pluginBase` cambió y la página se recarga (el layout y los buffers sin guardar quedan en el servidor).
- Las tablas `RESUBSCRIBE` y `REPLAY` están en `app/src/lib/web-transport.js`.

## 3. Lo que no está en el navegador

`features` del `hello` dice qué ofrece el servidor; la UI oculta el resto en vez de fallar (`app/src/lib/platform.js`, `app/src/commands/availability.js`):

| Feature | En `capy-web` | Qué se oculta |
| --- | --- | --- |
| `ssh` | no | Espacios SSH, botón de servidor, comandos `SSH: …` |
| `notes` | no | Crear notas; un `.capynote` no abre el visor de notas |
| `updates` | no | Búsqueda e instalación de actualizaciones |
| `window` | no | Controles y bordes de ventana, ícono de la app |
| `desktopApps` | no | «Abrir en VS Code», «Abrir con…», carpeta de config, lanzador web, fuentes del sistema |
| `desktopNotifications` | no | Notificaciones de agentes |
| `plugins` | sí | Módulos laterales y mascotas. Los muestreos (`capy.watch`) son por pestaña: cada una recibe su `plugin-poll` y al cerrarse se cancelan los suyos |

Los enlaces externos se abren en una pestaña nueva (`app/src/lib/links.js`), con la misma regla que el escritorio: solo `https` o `http` locales.

## 4. Seguridad

- **Subidas para agentes:** `POST /capy-upload/<clave>?name=…` con los bytes crudos (sin base64). Misma clave aleatoria por arranque que los plugins, solo en el `hello` autenticado; además exige `Origin` = `Host`, `Content-Length` hasta 20 MiB (`MAX_UPLOAD_BYTES`) y un plazo de 120 s. El nombre se reduce a un componente `[A-Za-z0-9._-]` y el archivo va a una carpeta nueva y privada de `/tmp/capy-prompts` (`capy_host::upload::stage_upload`).
Resumen; el detalle está en `.docs/security.md` §8.

- Escucha en `127.0.0.1` por defecto y avisa si se enlaza fuera de loopback: el cifrado lo pone el túnel (`ssh -L`) o un proxy TLS.
- Token de 256 bits. `capy-web` imprime `http://…/#token=…`: el fragmento nunca viaja al servidor; la UI lo guarda en el `localStorage` de ese origen (que incluye el puerto) y lo quita de la barra de direcciones.
- La página y sus archivos son públicos (el mismo bundle del release); los archivos de plugins, no: exigen la clave de `pluginBase`, aleatoria por arranque, que solo recibe un WebSocket autenticado. Los SVG de esa ruta van con `Content-Security-Policy: sandbox` y `_appicon` busca íconos por nombre, nunca por ruta. Lo que exige el token es el WebSocket: el upgrade de `/ws` exige que `Origin` coincida con `Host`, y el primer mensaje debe ser `{type:"auth", token}`; si no coincide responde `{type:"denied"}` y cierra, y la UI deja de reconectar y pide abrir la URL de nuevo.
- Sin cookies: el navegador manda una cookie de `127.0.0.1` a cualquier puerto, así que cualquier servidor local que el usuario visitara podría reutilizarla.
- Los archivos estáticos se resuelven dentro de `dist/` (sin `..`).

## 5. Atajos del navegador

El navegador se queda con algunos atajos y la página nunca los recibe: `Ctrl+W`, `Ctrl+Shift+W`, `Ctrl+T`, `Ctrl+Shift+T`, `Ctrl+N`, `Ctrl+Shift+N`, `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+PgUp`/`PgDn` y `Ctrl+1…9` (`BROWSER_RESERVED` en `app/src/keymap/keymap.js`). En `capy-web` esos atajos no se asignan, así que la paleta no muestra un atajo que no funciona; sus acciones siguen en la paleta (`Ctrl+Shift+P`).

- **Copiar en la terminal:** `Ctrl+Shift+C` abre las DevTools en Chrome, así que en el navegador no se intercepta; se copia con `Alt+C` o con la paleta («Terminal: copiar la selección»).
- **Pegar:** `Ctrl+Shift+V` (o `Shift+Insert`) es el pegado propio del navegador: la terminal lee el evento `paste`, sin pedir permiso de portapapeles. `Alt+V` pega leyendo el portapapeles con la API del navegador (Chrome pide permiso la primera vez; Firefox muestra un botón «Pegar»). Una imagen pegada (con `Ctrl+Shift+V` o `Alt+V`), un archivo soltado sobre la terminal o adjuntado con el clip de la cabecera del panel (o «Terminal: adjuntar archivos o imágenes para el agente…») **se sube** a la máquina y su ruta se escribe en la terminal; los agentes como Claude Code la adjuntan. El agente no puede leer el portapapeles del navegador, así que este es el camino (`app/src/lib/upload.js`).
- **Notificaciones:** paleta -> «Notificaciones: avisarme en este navegador cuando un agente espera» pide permiso; desde ahí un agente que espera o termina avisa con una notificación del navegador (`app/src/lib/notify.js`).

## 6. Archivos

| Qué | Dónde |
| --- | --- |
| Servidor HTTP/WS, colas, frames binarios | `crates/capy-web/src/server.rs` |
| Token, `Origin`, archivos estáticos | `crates/capy-web/src/auth.rs` |
| Estado compartido, un `HostState` por navegador, `hello` | `crates/capy-web/src/state.rs` |
| Transporte del navegador | `app/src/lib/{ipc,web-transport,platform,links,clipboard,window}.js` |
| Tests | `crates/capy-web/tests/integration.rs`, `app/src/lib/{web-transport,platform}.test.js`, `app/src/commands/availability.test.js` |
