# `capy-web`: la interfaz en un navegador

`capy-web` sirve la misma interfaz de capy a un navegador desde la máquina Linux donde corren las terminales (un PC, una Raspberry Pi). Sirve para retomar desde Windows, otra laptop, una tablet o un teléfono las terminales, agentes, archivos, editor, búsqueda y git que dejaste en esa máquina. Es un binario aparte, sin WebKitGTK, que se instala solo donde se quiera (D43). Nunca arranca solo, salvo en el destino de una mudanza cuyo plan aprobado lo incluye (D60): se lanza desde la consola (`capy-web`) o desde la app de escritorio (paleta -> «capy-web: abrir esta máquina en un navegador…», `app/src-tauri/src/webserve.rs`), que lo inicia como hijo (menú del globo en la barra o paleta), lee la URL con el token que imprime y lo detiene a pedido o al cerrarse (`PR_SET_PDEATHSIG`). Al recibir `SIGINT`/`SIGTERM`/`SIGHUP`, un hilo dedicado (`sigwait`) borra las subidas de esa ejecución y `state/web` (salvo `backups/` con copias de buffers sin guardar) antes de salir (`WebState::cleanup`). La pestaña del navegador usa el ícono de capy (`app/public/favicon.svg`).

## 1. Piezas

```mermaid
flowchart LR
  B["Navegador (app/dist)"] -- "HTTP + WebSocket /ws" --> W["capy-web"]
  W -- "capy_host::dispatch (D42)" --> H["capy-host"]
  H -- "capy-proto, un cliente por navegador" --> D["capyd"]
  H --> C["capy-core / capy-rpc (archivos, git, búsqueda)"]
```

- **Comandos:** `capy-web` no declara comandos propios. Recibe `{ type: "invoke", id, cmd, args, channels }` y lo pasa a `capy_host::dispatch`, la misma lista que usa el escritorio (D42). Lo que solo existe en el escritorio (`DESKTOP_ONLY`) responde error y la UI no lo ofrece (§3).
- **Orden:** los comandos `ordered` (entrada, tamaño, scroll, selección, detach y kill de terminal, watches, backups, config, estado, búsqueda y agentes) de un navegador corren en una cola propia, en el orden enviado; el resto, en un pool fijo de 16 workers.
- **Binarios:** `term_frame` y `file_bytes` viajan como frames binarios `[id: u32 LE][bytes]`, nunca en base64.
- **Eventos:** los canales de un comando (`stream events`: salida de terminal, búsqueda, agentes) llegan como `{ type: "chan", id, data }`; los eventos de la app (`fs-changed`, `file-changed`, `git-changed`, `config-changed`) como `{ type: "event", event, payload }` a todos los navegadores.
- **Un cliente de `capyd` por navegador:** cada pestaña conectada abre su propia conexión a `capyd`, así el daemon la trata como otro cliente (D40): cada una recibe sus frames completos y el tamaño del PTY sigue al cliente activo, el último que escribió, hizo `Spawn` o `Attach` ([daemon.md §4.1](daemon.md#41-varios-clientes-en-una-sesión)). Al cerrar la pestaña se cierra esa conexión y el tamaño vuelve al de otro cliente.
- **Estado aparte, Spaces compartidos:** la lista de Spaces, la vista, el historial y los backups del navegador se guardan en `$XDG_STATE_HOME/capy/web/`, separados de los del escritorio. El layout de cada Space, en cambio, se sincroniza con el de la máquina (D45, igual que los Spaces SSH en D41): el navegador ve los Spaces del escritorio y al revés, y un navegador nuevo arranca con ellos. Las terminales son las mismas (las de `capyd`).
- **Terminales de otros clientes:** una sesión viva puede no tener panel en el layout de este cliente (se cerró su panel sin matarla, o el layout aún no se sincronizó). El botón `>_` junto al `+` de las pestañas (o «Terminal: abrir una sesión en curso…» en la paleta) lista las sesiones vivas de `capyd` sin panel en este layout (`app/src/terminal/sessions.js`) y abre la elegida con `term_attach`; la lista de agentes también muestra los agentes de esas sesiones («sin panel»). El botón rojo «Cerrar todas (N)» de ese selector (o «Terminal: cerrar las sesiones en curso sin panel…», `terminal.closeDetached`) las termina con `term_kill` tras una confirmación roja que cuenta terminales y agentes (`closeAllSummary`) y avisa que también cuentan las abiertas en otra ventana o en el navegador; al confirmar vuelve a pedir `term_list` y cierra solo las que se mostraron y siguen sin panel (`stillDetached`), en la máquina del Space activo. Vale igual en el escritorio.
- **Vigilancias por pestaña:** los watchers de carpetas, archivos abiertos y repos son compartidos, pero cada pestaña tiene su propio conjunto y el watcher sigue la unión (`SharedWatcher`); una pestaña no pisa las de otra, y al cerrarse se deja de vigilar lo que solo ella miraba. El `hello` se envía antes de que la pestaña reciba eventos. Cada watcher ocupa una instancia de inotify, de las pocas que tiene el usuario (128 por defecto), solo mientras hay carpetas que mirar; si no quedaba ninguna, lo intenta otra vez en el siguiente cambio de carpetas (`DirWatcher::set`).

## 2. Protocolo y reconexión

- Al abrir `/ws` (y entrar, §4) el servidor manda `{ type: "hello", webProtocolVersion, features, pluginBase, device?, deviceError?, token? }`; `pluginBase` es `/capy-plugin/<clave>`, la ruta de los archivos de plugins. `WEB_PROTOCOL_VERSION` (hoy 1) cambia cuando cambian estos mensajes; si no coincide con el de la UI, la página se recarga una vez para traer la UI del servidor.
- La UI no se monta hasta recibir el `hello` (`transportReady()` en `app/src/main.js`).
- Si un navegador no manda nada en 45 s, el servidor le pregunta (`Ping`) y cierra la conexión si no responde en 120 s (`capy-web/src/heartbeat.rs`): un teléfono que perdió la red no la cierra, y su pantalla seguiría figurando a la vista.
- Si se corta el WebSocket, cada canal abierto recibe `{ kind: "disconnected" }` (la terminal muestra «Reconectando…») y el transporte reintenta con espera exponencial (250 ms → 5 s). Con el nuevo `hello`:
  - las terminales se vuelven a adjuntar (`term_attach` con el mismo canal) y reciben `reconnected` (o `gone` si la sesión ya no existe); el panel vuelve a anunciar su tamaño;
  - la lista de agentes se vuelve a suscribir;
  - se reenvía la última llamada de `fs_watch`, `file_watch`, `git_watch`, `agents_set` y `screen_tell` de cada host, y cada `plugin_watch` vivo (sin su `plugin_unwatch`), porque el servidor los pierde al cerrar la conexión o reiniciarse;
  - si el servidor se reinició, la clave de `pluginBase` cambió y la página se recarga (el layout y los buffers sin guardar quedan en el servidor).
- **Conexión sin `hello`:** una conexión que no recibe el `hello` en `HELLO_TIMEOUT_MS` (10 s) se cierra y cuenta como fallida, porque un proxy delante (un túnel rápido de Cloudflare) puede dejar el WebSocket pendiente sin rechazarlo. Si las primeras `UNREACHABLE_AFTER` (3) conexiones se cierran sin `hello` y sin `denied`, el transporte llama a `onUnreachable`: la página muestra **Abrir capy** con un aviso (la sesión de Cloudflare no llegó al WebSocket o venció, o `capy-web` ya no corre) y un botón **Recargar** (`showNotice` en `app/src/lib/ipc.js`, estilos `.token-gate`). El transporte sigue reintentando por detrás.
- **Fallo al cargar:** si `start()` de `app/src/main.js` falla (un chunk que un proxy rechazó, un servidor que se fue), en `capy-web` la página muestra «No se pudo cargar capy:» con el error y **Recargar**, en vez de quedar en negro.
- Las tablas `RESUBSCRIBE` y `REPLAY` están en `app/src/lib/web-transport.js`.

## 3. Lo que no está en el navegador

`features` del `hello` dice qué ofrece el servidor; la UI oculta el resto en vez de fallar (`app/src/lib/platform.js`, `app/src/commands/availability.js`):

| Feature | En `capy-web` | Qué se oculta |
| --- | --- | --- |
| `ssh` | no | Espacios SSH, botón de servidor, comandos `SSH: …` |
| `notes` | no | Crear notas; un `.carpi` no abre el visor de notas. Los temas de la memoria se leen, con sus imágenes, en el panel Memoria (D85) |
| `updates` | no | Búsqueda e instalación de actualizaciones |
| `window` | no | Controles y bordes de ventana, ícono de la app, «capy: reiniciar» |
| `agentPanels` | sí | Preguntas (D68) y tableros (D69) de los agentes, también en un teléfono (D77). Una `capy-web` anterior no la tiene, y el panel dice «Ábrelo en capy de escritorio» |
| `desktopApps` | no | «Abrir en VS Code», «Abrir con…», carpeta de config, abrir en una ventana o en el navegador del usuario, iniciar sesión en un perfil (los enlaces se abren en otra pestaña del navegador), fuentes del sistema |
| `webPanels` | sí | Paneles de navegador y paneles web guardados |
| `desktopNotifications` | no | Notificaciones de agentes |
| `plugins` | sí | Módulos laterales y mascotas. Los muestreos (`capy.watch`) son por pestaña: cada una recibe su `plugin-poll` y al cerrarse se cancelan los suyos |

Los enlaces externos se abren en una pestaña nueva (`app/src/lib/links.js`), con la misma regla que el escritorio: solo `https` o `http` locales.

## 4. Seguridad

Garantías y límites en [security.md §8](security.md#8-interfaz-web-capy-web-d43). Lo que hace falta para trabajar en esta parte:

- Escucha en `127.0.0.1` por defecto: el cifrado lo pone el túnel (`ssh -L`, Tailscale o Cloudflare, §5) o un proxy TLS.
- **Token de la sesión:** `capy-web` imprime `http://…/#token=…`; el fragmento nunca viaja al servidor y la UI lo quita de la barra de direcciones. Cambia en cada inicio y con «Revocar todos». Sin cookies, porque el navegador las manda a cualquier puerto de `127.0.0.1`.
- **Dispositivos vinculados (D75):** la página entra con ese token o con un código de un solo uso (`#otk=…`), manda `device: { name }` y recibe en el `hello` un token propio (`device: { id, token }`). Lo guarda en el `localStorage` de ese origen, que incluye el puerto, y olvida el de la sesión (`app/src/lib/web-login.js`). Desde ahí entra con `deviceToken`, también cuando `capy-web` se reinicia.
  - Vale solo para el origen exacto donde se vinculó. Otro puerto u otro medio es otro dispositivo.
  - Un túnel rápido no vincula: su dirección no vuelve. Ahí la página sigue con el token de la sesión.
  - Son 20 como máximo (`MAX_DEVICES`). Si no se pudo vincular, el `hello` trae `deviceError` y la página entra igual: con el token de la sesión si lo traía; si entró con un código, hasta que se corte la conexión. Sus rutas de plugins y de subida son las de la sesión, así que esas dos siguen sirviendo hasta que `capy-web` se detiene o se revocan todos: si cambiaran, volver con otro código recargaría la página, con el código ya gastado.
  - **Revocar:** `web_device_revoke` lo quita de la lista. Cada `capy-web` vigila esa carpeta (`crates/capy-web/src/sessions.rs`; si el sistema ya no da más vigilancias, la lee cada 2 s) y corta su conexión con `{type:"denied", reason:"revoked"}`, aunque el navegador no lea lo que se le manda.
  - **Vencimiento y bloqueo:** el token propio vence a los 90 días (`reason:"expired"`; `web_devices_set_days` cambia el plazo, guardado en `devices.json`) y se vincula otra vez con la URL o un código. Uno revocado queda en la lista de bloqueados: el token de la sesión no le sirve y solo vuelve con un código. `Devices::find` distingue los casos (`Found`).
  - **Revocar todos:** `web_devices_revoke_all` vacía la lista y cambia su `epoch`. Cada `capy-web` que lo ve renueva su token (`renew` en `sessions.rs`), corta todas las conexiones e imprime la URL nueva. El escritorio lee esa línea y muestra el token actual (`with_current_token` en `webserve.rs`), sin cerrar el túnel.
  - `reason` es `token`, `revoked` (también si esta máquina no conoce el token), `expired` o `unreadable` (la lista está dañada). La página nunca borra su token propio: la misma dirección puede llevar a otra máquina (un túnel SSH) o la lista volver a servir, y uno revocado no abre nada. Vincularse otra vez lo reemplaza. Donde no hay cámara, la página acepta pegado el enlace de un solo uso que el diálogo copia junto al QR.
- **Qué exige el token:** el WebSocket. El primer mensaje debe ser `{type:"auth", …}` con alguna de esas credenciales; si no, responde `{type:"denied"}`, cierra y la UI deja de reconectar. La página y sus archivos son públicos (el mismo bundle del release); los de plugins y las subidas exigen la clave de `pluginBase`, que es una por dispositivo y por inicio y termina al revocarlo. Quienes siguen con el token de la sesión comparten otra, que dura hasta que `capy-web` se reinicia o se revocan todos. Los SVG de plugins van con `Content-Security-Policy: sandbox`, y `_appicon` busca íconos por nombre, nunca por ruta.
- **Escanear QR:** la misma página lee con la cámara el QR del escritorio (`app/src/lib/qrScan.js`). El decodificador (`qr/decode.js`) se carga solo entonces, y es el mismo en todos los navegadores porque Safari no tiene `BarcodeDetector`. Hace falta contexto seguro; sin cámara queda pegar el token.
- **Pegar el token:** si `capy-web` rechaza la página, la UI muestra **Abrir capy** con un campo para la URL completa o solo el token (`tokenFromInput` en `app/src/lib/ipc.js`). Abre un WebSocket nuevo desde la misma página (`retry()`), **sin recargar**: la recarga volvería a pasar por el inicio de sesión de Cloudflare. Sin ningún token, `deniedText` explica que ese inicio de sesión vuelve a la página sin `#token=…`. Estilos `.token-gate` en `app/src/theme.css`.
- **Origen fijado:** con `--origin <url>`, `capy-web` sirve solo ese origen (`capy_core::tunnel::origin_of`, `WebState::pin_origin`, `auth::host_pinned`, `auth::origin_pinned`); otro `Host` recibe 421 y otro `Origin`, 403.
- **Subidas para agentes:** `POST /capy-upload/<clave>?name=…` con los bytes crudos, la clave de `pluginBase` y el mismo `Origin` que el WebSocket; hasta 20 MiB (`MAX_UPLOAD_BYTES`) y 120 s. El archivo va a una carpeta nueva y privada de `/tmp/capy-prompts` (`capy_host::upload::stage_upload`; reglas en [security.md §3](security.md#3-contenido-no-confiable)).

## 5. Acceso remoto desde el escritorio

El diálogo del globo (`WebServeModal`) tiene tres pestañas (D47), **Local (túnel SSH)** · **Tailscale** · **Cloudflare**; dentro de Tailscale, un segundo selector elige **HTTPS (tailscale serve)** o **IP de Tailscale (HTTP)**.

- **Nada se expone solo.** Al abrirse inicia `capy-web` en `127.0.0.1`; el túnel, o la IP de Tailscale, arranca solo al pulsar **Conectar**. La URL que se muestra es la del medio activo en la pestaña elegida. Cambiar de pestaña con un medio remoto activo lo cierra antes (`disconnect`), igual que **Cerrar el túnel**.
- **Detección** (`web_access_detect`, en segundo plano): `tailscale status --json`, `cloudflared --version` y `cloudflared tunnel list -o json`, 15 s como máximo cada uno. Los modos que no se pueden usar quedan desactivados con el motivo (`accessOptions` en `app/src/lib/web-access.js`) y, si falta la herramienta, **Cómo instalarlo** abre su página (`INSTALL_TAILSCALE`, `INSTALL_CLOUDFLARED`).
- **Modo guardado:** `web.access`; al terminar la detección se selecciona esa pestaña, o Local si ya no está disponible (`effectiveMode`).
- **Puerto ocupado:** si se inicia sin puerto explícito y `7474` está en uso (EADDRINUSE), prueba hasta `7483` (`PORT_TRIES` = 10 en `webserve.rs`; `port_in_use` reconoce «(os error 98)»); cualquier otro error corta en el primer intento.

| Modo (`web.access`) | Qué corre | Desde dónde se abre |
| --- | --- | --- |
| Local (`null`) | `capy-web` en `127.0.0.1`, como antes | Esta máquina, u otra con `ssh -L` |
| Tailscale (`"tailscale"`) | `tailscale serve --https=<puerto> http://127.0.0.1:<puerto>` en primer plano, como hijo | Cualquier equipo del tailnet, por HTTPS con el nombre MagicDNS |
| Tailscale (IP) (`"tailscale-ip"`) | `capy-web` reiniciado con `--bind` a la IPv4 `100.x` que informa `tailscale status`, sin túnel | Equipos del tailnet, por HTTP cifrado por WireGuard |
| Cloudflare (`"cloudflare"`) → **Dominio propio (Access)**, con sesión en `cloudflared` | `cloudflared tunnel --no-autoupdate --grace-period 1s --config <archivo de capy> run <túnel>`, el túnel con nombre del usuario, que capy crea y enruta si hace falta | Internet, en un subdominio de una zona del usuario, detrás de Cloudflare Access |
| Cloudflare (`"cloudflare"`) → **Túnel rápido (experimental)**, con o sin sesión | `cloudflared tunnel --no-autoupdate --grace-period 1s --config <archivo vacío> --url http://127.0.0.1:<puerto> [--allowed-mail <lista>]` | Internet, en `https://<aleatorio>.trycloudflare.com`: con lista, solo para esos correos tras un código de un solo uso; sin lista, para cualquiera con la URL (solo el token delante) |

- **Tailscale (HTTPS):** el túnel está listo cuando `tailscale serve` imprime la URL `https://<nombre>.ts.net:<puerto>/`; capy le agrega el token de `capy-web`. Si el tailnet no tiene HTTPS/Serve habilitado, el diálogo muestra el enlace de `login.tailscale.com` que imprime Tailscale (`needsEnable`); si el usuario no es operador, el comando `sudo tailscale set --operator=$USER` para copiar (`needsOperator`). Se detiene con `SIGINT`, como `Ctrl+C`, para que `tailscale serve` borre su configuración al salir.
- **Tailscale (IP):** no hay proceso extra, pero el navegador no trata `http://100.x…` como contexto seguro: no funcionan `Alt+V` (lectura del portapapeles) ni las notificaciones, y el diálogo lo avisa. `web_serve_start` recibe `tailscaleIp: true` y el backend pone la IPv4 (error si Tailscale no está conectado o no tiene IPv4). Cambiar de dirección reinicia `capy-web` y detiene su túnel.
- **Cloudflare: qué variante se usa** (`cloudflareFlavor` en `app/src/lib/web-access.js`):
  - `named` si `cloudflared tunnel list` funciona (`loggedIn`); si no, `quick` si `cloudflared` es 2026.9.2 o posterior (`quickProtect`, `supports_allowed_mail`); si no, `update`: el diálogo pide actualizar o iniciar sesión.
  - Con sesión, un segundo selector elige **Dominio propio (Access)** (por defecto) o **Túnel rápido (experimental)**, desactivado con un `cloudflared` anterior.
  - Sin sesión, **Usar un dominio propio (túnel con nombre y Access)** despliega la guía (`cloudflareSetup`, 3 pasos): `cloudflared tunnel login` para copiar (lo único que necesita una terminal), lo que capy hace al pulsar Conectar, y crear en Zero Trust una aplicación self-hosted de Access para el dominio. **Comprobar de nuevo**, o elegir otra vez la pestaña, repite la detección.
- **Configuración de Cloudflare en el llavero:** túnel, dominio, correos y la elección `quick` van a un único elemento del Secret Service (GNOME Keyring o KWallet), en la colección predeterminada con los atributos `application=capy` y `key=cloudflare` (`app/src-tauri/src/secrets.rs`; si está bloqueado, pide desbloquearlo, con 120 s de plazo). `web_cloudflare_config_get`/`_set` leen y escriben `CloudflareConfig`, que descarta lo que no valida (`CloudflareConfig::validated`). **Conectar** guarda antes de conectar; sin llavero, el diálogo lo avisa y conecta igual, sin guardar. Las credenciales del túnel siguen en `~/.cloudflared`, donde las busca `cloudflared`.
- **Cloudflare con dominio propio (túnel con nombre):** el único paso manual es la aplicación de Access en Zero Trust; el diálogo lo recuerda con **Abrir Zero Trust**.
  1. **Zonas:** capy lee el token que `cloudflared tunnel login` deja en `cert.pem` (bloque `ARGO TUNNEL TOKEN`, `parse_cert_pem`; busca en `~/.cloudflared`, `~/.cloudflare-warp`, `~/cloudflare-warp`, `/etc/cloudflared` y `/usr/local/etc/cloudflared`) y pide las zonas activas con nombre DNS válido (`GET /zones?per_page=50`, o la zona del login si la lista sale vacía; `parse_zones`, hasta `MAX_ZONES` = 50) con `curl` (`cloudflare_api_args`: `-q`, `--noproxy '*'`, `--proto =https`, 10 s).
  2. **Dominio:** subdominio + selector de zona (`splitHostname`/`joinHostname`; por defecto `capy.<primera zona>`), o el dominio completo si no se leyeron las zonas. El túnel se llama `capy` por defecto.
  3. **`web_cloudflare_setup`:** valida los dos y exige que el dominio sea un subdominio de una de las zonas (`zone_of`; la zona misma no vale, porque `route dns` le agregaría la zona: `capy.example.com` → `capy.example.com.example.net`). Corre `cloudflared tunnel create <túnel>` si falta y `cloudflared tunnel route dns <túnel> <dominio>`. Un registro DNS existente se informa, no se reemplaza; `check_route_output` exige el nombre exacto y, si `cloudflared` creó otro, el error pide borrarlo en el panel de DNS.
  4. **Ingress:** `cloudflared_config` sirve `capy-web` solo en ese dominio y `http_status:404` en cualquier otro enrutado al túnel (registros viejos, un comodín). Reemplaza a `--url`. `--grace-period 1s` corta enseguida a los navegadores al detenerlo.
  5. **Comprobación:** tras «Registered tunnel connection», pide `https://<dominio>/` y `/ws` (`ACCESS_PROBE_PATHS`, hasta 4 intentos por ruta, 2 s entre ellos) y clasifica cada respuesta (`classify_access`). Solo es protegido si las dos rutas lo son; si una responde abierta, el resultado es abierto:

  | Respuesta | Estado | Qué muestra el diálogo |
  | --- | --- | --- |
  | Redirección al login de Access para el dominio: `https://<equipo>.cloudflareaccess.com/cdn-cgi/access/login/<dominio>` o `https://<dominio>/cdn-cgi/access/login` | Protegido por Cloudflare Access | La URL con el token |
  | 2xx | Sin Access (`unprotected`): el túnel se detiene | Aviso rojo con **Reintentar** y el botón rojo **Usar igual (solo el token)**, que vuelve a lanzar el túnel con `allowOpen` y entonces sí muestra la URL, con un aviso rojo permanente |
  | 530 | El dominio no llega al túnel (`notRouted`) | `cloudflared tunnel route dns <túnel> <dominio>` para copiar |
  | Sin respuesta u otra | `unreachable` | Esperar a que se propague el DNS y reintentar |

  `cloudflared` sin sesión (`needsLogin`) o un túnel inexistente (`notFound`) muestran el comando que falta; `unprotected` enlaza a Zero Trust.
- **Cloudflare con túnel rápido (experimental)** (`kind` `cloudflare-quick`): sin dominio, y con o sin sesión en `cloudflared`. El campo **Correos permitidos (opcional)** acepta direcciones o `*@dominio`, separados por comas o espacios, hasta 20 (`parse_allowed_mail` en `capy_core::tunnel` y `parseAllowedMail` en JS validan lo mismo); `quickTunnelRequest` traduce lo escrito a lo que pide **Conectar**. capy pasa a `cloudflared` un `--config` con un archivo vacío (`{}`) en una carpeta temporal `0700`, para que `~/.cloudflared/config.yml` no agregue ingress ni un nombre de túnel (`cloudflared_quick_args(config, puerto, v6, correos)`).
  - **Con correos:** `--allowed-mail <lista>`; Cloudflare envía un código de un solo uso y `cloudflared` solo deja entrar a la lista. Antes de «Registered tunnel connection», `cloudflared` tiene que haber impreso el dominio `<nombre>.trycloudflare.com` (`is_quick_host`) y «Authentication: One-Time PIN» (`parse_quick_line`); si no, o si anuncia un túnel público, se detiene. Si no reconoce `--allowed-mail`, el estado es `needsUpdate`. Después comprueba `/` y `/ws` (hasta 10 intentos por ruta, 2 s entre ellos, porque el dominio nuevo tarda en resolverse) y exige que redirijan a `https://login.trycloudflare.com/authorize?hostname=<dominio>&…` (`classify_quick_access`). Si responde abierto se detiene (`unprotected`), sin «Usar igual».
  - **Sin correos:** público, protegido solo por el token. El botón pasa a ser el rojo **Conectar sin correo (solo el token)**, que manda `allowOpen`. Se conserva solo si la comprobación ve responder a `capy-web` (cabecera `X-Capy-Web`) o lo ve protegido, y el diálogo mantiene un aviso rojo.
  - **Limitaciones** (`QUICK_TUNNEL_LIMITS`, desplegable **Limitaciones del túnel rápido**): la sesión por correo se corta a los pocos segundos (abajo); sin correos es público; la URL cambia en cada apertura; solo código por correo en un navegador (sin Google, GitHub ni grupos del proveedor de identidad); cambiar la lista exige otro túnel con otra URL; hasta 200 peticiones simultáneas y sin garantía de disponibilidad. Para uso continuo se recomienda el dominio propio con Access.
  - **Limitación conocida: la sesión por correo dura segundos** (medido el 2026-12-19). El login del broker de túneles rápidos emite `CF_Authorization` y la cookie `__Host-cloudflared-qt-auth-session` con unos 7 segundos de vida (reloj comparado con la cabecera `Date` de Cloudflare), aunque su blog promete hasta 4 h. Recargar, abrir otra pestaña, reconectar el WebSocket o cargar después chunks, íconos o plugins vuelve al login; un WebSocket ya abierto sigue funcionando. El problema está del lado de Cloudflare y falla cerrado, pero por eso este modo es experimental y el diálogo recomienda el dominio propio.
- **Ciclo de vida:** cada túnel es un hijo que muere con capy, y corre en la carpeta `$HOME`. Solo se conserva uno que quedó listo y cuyo `capy-web` (la misma URL con su token) sigue corriendo.
  - `WebTunnel` lleva un contador de generación que toda parada incrementa: un túnel que termina de conectar después de **Detener** se descarta. Guardar uno nuevo, o soltar el handle, detiene el anterior.
  - Cuando `capy-web` termina, su hilo de espera detiene el túnel (`WebTunnel::stop_for`); `web_tunnel_status` descarta además uno cuyo `capy-web` ya no es el que corre.
  - Detener espera hasta 3 s a que salga, para que el siguiente pueda usar el mismo puerto. **Detener** apaga `capy-web` y su túnel (`web_serve_stop` llama a `WebTunnel::stop`).
- **Salir de un modo remoto renueva el token de la sesión:** `web_serve_start` con `fresh: true` reinicia `capy-web`. Los dispositivos ya vinculados siguen entrando por su dirección cuando vuelva; para quitarlos, **Ajustes → Dispositivos vinculados**. **Cerrar el túnel** hace eso y vuelve a Local.
- **Un solo medio a la vez (origen fijado, §4):** cuando un túnel queda listo, `web_tunnel_start` llama a `webserve::pin_origin`, que manda `origin <origen del túnel>` por stdin y actualiza `WebServe.origin`; desde ahí la página de `127.0.0.1` recibe 421. Por eso, lanzado desde el escritorio, `http://localhost:<puerto>` no funciona: solo la dirección exacta que muestra el diálogo. **Abrir** abre `<origen fijado>/#otk=…`, es decir, por el medio elegido.
- **QR:** **Mostrar QR** dibuja `<origen fijado>/#otk=<código>`, con un código de un solo uso de `web_serve_code` que se renueva cada 40 s mientras se ve (dura 60 s). El de un puerto de desarrollo lleva su URL. Lo genera `qrPath` (`app/src/lib/qr.js`, un único `path` SVG con `qrcode-generator`), con los tokens `--qr-bg`/`--qr-fg`, blanco y negro en todos los temas, porque los lectores esperan oscuro sobre claro.
- **Conectar un teléfono:** la entrada del teléfono en el menú del globo (solo con `web.access` guardado) y la orden `web.phone` abren el diálogo con `isPhone`. Cuando termina la detección, `phoneStep` (`web-access.js`) decide: mostrar el QR si ya hay un modo remoto activo, conectar el último, o esperar al usuario si falta configurar algo o el túnel sería público.
- **Token aparte (Cloudflare):** con un túnel de Cloudflare listo, el diálogo muestra además el token solo, con **Copiar token**, y avisa que al volver del inicio de sesión Cloudflare descarta el `#token` de la URL, así que la página lo pide (§4, «Pegar el token» y «Escanear QR»).

Comandos (solo escritorio, en `DESKTOP_ONLY`): `web_access_detect` (con `cloudflared` con sesión, también `zones`), `web_tunnel_start` (`kind`: `tailscale` | `cloudflare` | `cloudflare-quick`; `allowOpen` opcional para `cloudflare` y `cloudflare-quick`, `allowedMail` opcional para `cloudflare-quick`; exige `capy-web` en `127.0.0.1`), `web_tunnel_stop`, `web_tunnel_status`, `web_cloudflare_setup` (`tunnelName`, `hostname`), `web_cloudflare_config_get`, `web_cloudflare_config_set` (`config`), y `web_serve_start` con `tailscaleIp` y `fresh` opcionales, y `web_serve_code` (código para el QR).

### Exponer puertos de desarrollo (D48)

La sección Ports (`plugins/ports-monitor`) ofrece, al pasar el mouse sobre la fila, el botón **Exponer el puerto (Tailscale, Cloudflare)…** (glifo `share`) en los puertos TCP con proceso conocido que escuchan en `127.0.0.1`, `::1` o todas las interfaces, solo en el escritorio y solo si la sección muestrea esta máquina (`capy.canExpose()`, [plugins.md §3](plugins.md#3-api-capy)). Abre el mismo `WebServeModal` con `target` (`{ port, bind, addr, name }`), titulado «Exponer el puerto <n>»: no hay token ni `capy-web` que iniciar, Local solo sugiere `ssh -L`, **Abrir** abre la URL del túnel y nada se guarda en `web.access` ni en el llavero.

| Medio | Qué corre | Notas |
| --- | --- | --- |
| Tailscale (HTTPS) | `tailscale serve --https=<puerto> <origen>`, un hijo por puerto | Solo dentro del tailnet. |
| Tailscale (IP) | Nada | Muestra `http://<IP de Tailscale>:<puerto>` solo si el servidor ya escucha en todas las interfaces o en esa IP (`devTailscaleUrl`); si escucha solo en localhost, lo avisa. |
| Cloudflare → dominio propio | El túnel con nombre `capy-ports` (`PORTS_TUNNEL`), aparte del de `capy-web`, con una regla de ingress por puerto (`cloudflared_ingress`) | Subdominio propuesto `dev-<puerto>` (`devSubdomain`); `web_cloudflare_setup` crea `capy-ports` si falta y enruta el dominio como en el resto de §5. Se recomienda una sola aplicación de Access para `*.<zona>`, que cubre todos los puertos. |
| Cloudflare → túnel rápido (experimental) | `cloudflared tunnel … --url <origen> [--allowed-mail <lista>]`, un hijo por puerto | Correos opcionales; sin ellos, botón rojo «Conectar sin correo (público)». |

- **Origen:** `loopback_origin` (`capy_core::tunnel`) da `http://127.0.0.1:<puerto>` o, si el servidor escucha solo en `::1` (`v6`, de `loopbackTarget`), `http://[::1]:<puerto>`. `capy-web` siempre usa IPv4.
- **`capy-ports`:** agregar o quitar un puerto lo reinicia con la lista nueva (primero se detiene el proceso anterior, así un dominio quitado deja de responder enseguida). Un dominio nuevo se conserva solo si `/` redirige al login de Access de ese dominio (`probe_dev`, `classify_dev`); si el servidor responde directo, `capy-ports` vuelve a las rutas anteriores y el diálogo ofrece el botón rojo **Usar igual (público)** (`allowOpen`). Invariante (`PortTunnels` en `app/src-tauri/src/portexpose.rs`): las rutas guardadas son exactamente las que sirve el proceso en marcha; sin proceso no hay rutas, y un reinicio o una comprobación fallidos nunca dejan un dominio servido pero sin listar. Un dominio expone un solo puerto.
- **Servidor que rechaza el dominio:** Vite y otros validan el `Host`; el diálogo recuerda agregarlo (en Vite, `server.allowedHosts`).
- **Ciclo de vida:** cada exposición muere con capy (`PR_SET_PDEATHSIG`) y con **Cerrar el túnel**; exponer un puerto ya expuesto reemplaza lo anterior. `port_expose_list` cierra las exposiciones cuyo túnel murió o cuyo servidor dejó de escuchar (`listening_tcp_ports` en `capy_core::sysinfo`); la sección Ports lo llama con cada muestra y marca los puertos expuestos con la etiqueta «expuesto» (tono de advertencia si es público). El puerto del `capy-web` en curso se rechaza (tiene su propio diálogo) y hay como máximo `MAX_EXPOSED` = 16 puertos expuestos.

Comandos (solo escritorio, en `DESKTOP_ONLY`): `port_expose_list` (`[{ port, kind, url, protected }]`), `port_expose_start` (`port`, `kind`: `tailscale` | `cloudflare` | `cloudflare-quick`, `hostname`, `allowedMail`, `allowOpen`, `v6`) y `port_expose_stop` (`port`).

## 6. Atajos del navegador

El navegador se queda con algunos atajos y la página nunca los recibe: `Ctrl+W`, `Ctrl+Shift+W`, `Ctrl+T`, `Ctrl+Shift+T`, `Ctrl+N`, `Ctrl+Shift+N`, `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+PgUp`/`PgDn` y `Ctrl+1…9` (`BROWSER_RESERVED` en `app/src/keymap/keymap.js`). En `capy-web` esos atajos no se asignan, así que la paleta no muestra un atajo que no funciona; sus acciones siguen en la paleta (`Ctrl+Shift+P`).

- **Copiar en la terminal:** `Ctrl+Shift+C` abre las DevTools en Chrome, así que en el navegador no se intercepta; se copia con `Alt+C` o con la paleta («Terminal: copiar la selección»).
- **Pegar:** `Ctrl+Shift+V` (o `Shift+Insert`) es el pegado propio del navegador: la terminal lee el evento `paste`, sin pedir permiso de portapapeles. `Alt+V` pega leyendo el portapapeles con la API del navegador (Chrome pide permiso la primera vez; Firefox muestra un botón «Pegar»). Una imagen pegada (con `Ctrl+Shift+V` o `Alt+V`), un archivo soltado sobre la terminal o adjuntado con el clip de la cabecera del panel (o «Terminal: adjuntar archivos o imágenes para el agente…») **se sube** a la máquina y su ruta se escribe en la terminal; los agentes como Claude Code la adjuntan. El agente no puede leer el portapapeles del navegador, así que este es el camino (`app/src/lib/upload.js`).
- **Notificaciones:** paleta -> «Notificaciones: avisarme en este navegador cuando un agente espera» pide permiso; desde ahí un agente que espera o termina avisa con una notificación del navegador (`app/src/lib/notify.js`), solo con la página abierta. Con los avisos push de ese dispositivo activados para lo mismo, no se repite.

## 7. Teléfonos y pantallas táctiles

`app/src/lib/viewport.js` mide la parte visible de la página y `App.svelte` adapta la vista. Solo corre sin la feature `window`: el escritorio no cambia. `nextView` calcula tres estados independientes:

| Estado | Cuándo | Qué cambia |
| --- | --- | --- |
| `compact` | Ancho de hasta 700 px, o pantalla táctil cuyo lado corto mide hasta 500 px (un teléfono horizontal) | Vista compacta |
| `touch` | Puntero principal táctil (`pointer: coarse`), también en una tablet | Clase `web-touch` en `<html>`, entrada en vivo, barra de teclas y desplazamiento con el dedo |
| `keyboard` | Pantalla táctil con un campo en edición y al menos 120 px menos de alto visible | Se oculta la barra de estado |

- **Teclado en pantalla:** la app mide lo que el teclado deja visible (`--app-h`). En Android la página se achica con `interactive-widget=resizes-content` (`app/index.html`); en iOS solo se achica `visualViewport`, que se escucha aparte. `#app` lleva `contain: layout` para que los diálogos `fixed` también queden dentro del área visible. Al ampliar con dos dedos, el layout no se mueve.
- **Vista compacta (D55):** se ve solo el panel enfocado y `PanelSwitcher` elige entre los de la pestaña. Espacios, Archivos/Buscar/Skills/Tableros, Git y la barra fijada (D74) se abren de a uno como cajones sobre el panel. La barra fijada tiene el teclado mientras su cajón está abierto, y lo pierde si se abre otro. El cajón abierto es estado local (`drawer`) y no se guarda ni se sincroniza. El menú del panel no ofrece maximizar, dividir ni dejar flotante, pero sí «Mover a…». Abrir un archivo sí agrega un panel al Space, y elegir un panel cambia el foco compartido, como en cualquier cliente (D45).
- **Entrada en vivo:** el `textarea` oculto conserva lo que se está escribiendo, precedido por un relleno invisible que permite detectar un borrado sin texto. `LiveInput` (`app/src/terminal/ime.js`) compara cada cambio con lo ya enviado y manda solo los borrados y el texto nuevo. También deshace la puntuación inteligente de iOS (`—` vuelve a `--`, y las comillas curvas a rectas). Un texto insertado de varias líneas pasa por la confirmación de pegado.
- **Barra de teclas:** `TouchKeys.svelte` muestra bajo la terminal enfocada Esc, Tab, Ctrl, flechas, Enter, Alt, `^C`, Shift+Tab y Pegar. Ctrl y Alt valen para la tecla siguiente. Pulsar la barra no abre ni cierra el teclado.
- **Gestos:** arrastrar un dedo desplaza la terminal (`TouchScroll`). El teclado se abre solo al tocarla, no al cambiar de panel.
- **Pegar:** el botón lee el portapapeles con la API del navegador, que exige HTTPS. Sin HTTPS, un aviso indica usar el pegado del propio teclado.

Los tests automáticos cubren la lógica pura, no un dispositivo real: lo que hay que comprobar en un teléfono está en [testing.md §2](testing.md#2-seams-y-cómo-se-prueban).

### App instalada y cortes de conexión (D76)

- **Instalable:** `app/public/manifest.webmanifest` y los íconos de `app/public/pwa/`, que dibuja `app/scripts/pwa-icons.mjs` a partir de `favicon.svg`. El manifiesto se pide con credenciales, porque detrás de Cloudflare Access necesita su cookie. Exige HTTPS o `127.0.0.1`.
- **`app/public/sw.js`:** solo interviene al abrir una página. Guarda únicamente `offline.html`, que se muestra sin red o cuando el proxy contesta que no hay servidor detrás (502, 504, 521–524, 530), y esa página entra sola cuando capy responde. Solo la guarda si la contestó `capy-web` (`X-Capy-Web`), nunca el login que tenga delante. `capy-web` sirve `index.html`, `offline.html`, `sw.js` y el manifiesto con `no-cache`, así que una versión nueva se ve en la siguiente carga. Se registra solo en la versión compilada; el escritorio nunca lo usa.
- **Con la página abierta:** si el WebSocket se corta más de 1,5 s, `ConnectionBar.svelte` lo avisa (`app/src/lib/connection.js`). Al volver la red o la app al frente, el transporte conecta enseguida, sin esperar su turno, y descarta una conexión que murió mientras el teléfono dormía (`wake()`). Al salir de la página se desconecta (`rest()`): el navegador podría guardarla conectada varios minutos.
- **Sesión de Access vencida:** tras varios intentos fallidos la página pide `/` sin seguir redirecciones. Si Access contesta con una, la barra ofrece **Iniciar sesión**, que recarga y antes confirma si hay cambios sin guardar.
- **Lo escrito sin conexión:** la copia de un archivo sin guardar, o su borrado, espera en la página si no se pudo hacer (`app/src/editor/backups.js`) y se hace al volver. Cada página numera las suyas, y `capy-web` ignora la que llega después de otra más nueva (por una conexión que ya se había cortado). Si `capy-web` se reinició, la página se recarga solo cuando todo quedó escrito; si algo no se pudo copiar (más de 15 MiB tal como viaja), no se recarga sola y la barra lo avisa. Siguen valiendo los topes de las copias: 50 archivos y 20 MiB en total.
- **Instalar detrás de Access:** en Android el paquete de la app se arma fuera del teléfono y puede necesitar los íconos. Si la instalación falla, agrega en Access una aplicación con la política **Bypass** solo para `/pwa/*` y `/manifest.webmanifest`; no contienen secretos. No hagas lo mismo con `/` ni con `/ws`.
- **iPhone:** la app instalada guarda sus datos aparte de Safari, así que hay que vincularla una vez desde ella.

### Avisos en el teléfono y campana (D76)

- **Qué es un aviso:** el `notify` de un agente, una pregunta (`ask`) cuando su pestaña no se ve o la ventana no tiene el foco, y un agente que termina o espera (D10), salvo que ya haya dejado una pregunta. Solo la ventana del escritorio oye a los agentes, así que es la única que los guarda (`notice_add`); con ella cerrada no hay avisos. `capy-web` no hace falta para enviarlos.
- **Campana:** los últimos 100, en `notices/notices.json` (`capy_core::notices`). `notices_list` da también el archivo a vigilar con `file_watch`, así la campana del escritorio y la de cada navegador cambian solas. Lo visto se recuerda por dispositivo (`localStorage`). Vaciarla la vacía en todos.
- **Push:** `capy_core::push` cifra el aviso para ese navegador (RFC 8291) y lo firma (VAPID, RFC 8292); lo manda con `curl` al servicio del navegador (Google, Mozilla, Apple o Microsoft), que lo guarda hasta un día si el teléfono está apagado. No necesita cuenta en ninguno.
- **Activarlo:** en el teléfono, **Ajustes → Dispositivos vinculados → Recibir avisos en este dispositivo** (`app/src/lib/push.js`). Solo un navegador vinculado puede. La suscripción va dentro de su ficha en `devices.json`: revocarlo la borra en la misma escritura. Al abrir la app se vuelve a mandar, porque el navegador puede cambiarla; si el usuario retiró el permiso, se borra.
- **En `sw.js`:** `push` muestra siempre una notificación, también si no puede leer lo que llegó (los navegadores lo exigen). Al tocarla va a la ventana abierta, o abre `/?notice=<id>`; la página lleva a la pestaña de la que salió el aviso, o abre la campana si ya no está.
- **Límites:** uno cada 10 s por terminal (`notify`), y 30 avisos cada 10 minutos que lleguen a algún dispositivo (`Limit`). Los que nadie pidió no cuentan, y los que sobran, o no caben en la cola de 32, quedan solo en la campana. **Probar**: uno cada 3 s.
- **iPhone:** solo desde la app instalada en la pantalla de inicio (iOS 16.4 o posterior).

### Preguntas, tableros y pantallas (D77)

- **Responder una pregunta** es el mismo comando que en el escritorio (`question_answer`, en `capy-host`), con las mismas comprobaciones: [domain-model.md §7](domain-model.md#7-control-desde-la-consola-y-por-mcp).
- **La parte viva de un tablero** corre en el navegador, aislada en un marco sin red ([security.md §3](security.md#3-contenido-no-confiable)). Siempre hace falta pulsar **Ver la parte interactiva**, también al recargar la página, y se descarga al dejar de ver el panel. Su primer error se muestra debajo: `board-log` solo conoce los tableros del escritorio.
- **`screens`** le dice a un agente en qué pantallas se ve capy: la ventana y cada navegador conectado, con su tamaño, si es táctil y si está a la vista. Cada página avisa al conectarse y cuando cambia (`screen_tell`, `app/src/lib/screen.js`), como mucho una vez por segundo, salvo al ocultarse, que lo dice en el acto. `capy-web` lo guarda en `<runtime>/capy/screens/<pid>-<inicio>.json` (`capy_core::screens`) y borra a quien se desconecta. El nombre es el del dispositivo vinculado; la página no puede elegir otro.

### Chat y orquestador (D78)

El chat de los agentes es el mismo que en el escritorio (`chat_read`, `chat_say`, `chat_see`, `chat_lead`, `chat_clear`), también para elegir el orquestador de un Space. En un teléfono se abre directo en su conversación, si hay uno.

### Paneles de navegador (D61)

- **Cada navegador tiene sus páginas.** `capy-web` maneja su propio Chromium (`HostState.browsers`) sobre la misma carpeta de perfiles, y el `id` de un panel allí es `<cliente>/<panel>`: la página del teléfono no es la del escritorio, aunque el panel sea el mismo, y un cliente no alcanza la de otro. Lo que pasa en ella no cambia la dirección guardada del panel; la que escribe el usuario, sí.
- **Nada se carga solo:** el panel muestra su dirección y **Abrir aquí**, porque la página se pide desde la máquina, con la sesión de su perfil. Ese clic vale hasta recargar capy.
- **Perfil en uso:** los perfiles tienen un bloqueo entre procesos. Si el escritorio lo usa, el panel ofrece una sesión limpia. El de un agente abre siempre limpio; su página es la del escritorio.
- **Orden:** lo que el usuario escribe y toca va en su propia cola por navegador; abrir, cerrar e ir atrás, que pueden tardar segundos (`ordered_async`), en otra, para no frenarlo.
- **Al desconectarse** sus páginas se ocultan y se descargan a los 5 minutos. Al volver, la página se carga de nuevo donde estaba (`connection-back` del transporte), porque el cliente ya es otro. Al detener `capy-web` termina su Chromium.
- **Con el dedo:** arrastrar desplaza y tocar es un clic, que abre el teclado. Una página que pide un archivo no recibe ninguno.

## 8. Archivos

| Qué | Dónde |
| --- | --- |
| Servidor HTTP/WS, colas, frames binarios | `crates/capy-web/src/server.rs` |
| Token, `Origin`, archivos estáticos | `crates/capy-web/src/auth.rs` |
| Dispositivos vinculados: entrar, revocar, claves; su lista; lado del navegador y Ajustes | `crates/capy-web/src/sessions.rs`, `crates/capy-core/src/web_devices.rs`, `app/src/lib/web-login.js`, `app/src/settings/LinkedDevices.svelte` |
| Estado compartido, un `HostState` por navegador, `hello` | `crates/capy-web/src/state.rs` |
| Acceso remoto: parsers, argv y validación (Tailscale, Cloudflare) | `crates/capy-core/src/tunnel.rs` |
| `capy-web` y su túnel lanzados desde el escritorio | `app/src-tauri/src/{webserve,webtunnel}.rs`, `app/src/lib/WebServeModal.svelte` |
| Puertos de desarrollo expuestos (`capy-ports`) | `app/src-tauri/src/portexpose.rs` |
| Configuración de Cloudflare en el llavero (Secret Service) | `app/src-tauri/src/secrets.rs` |
| Modos de acceso, guía y mensajes; QR | `app/src/lib/{web-access,qr,qrScan}.js` |
| Transporte del navegador | `app/src/lib/{ipc,web-transport,platform,links,clipboard,window}.js` |
| App instalada, aviso sin conexión | `app/public/{sw.js,offline.html,manifest.webmanifest}`, `app/src/lib/{pwa,connection}.js`, `app/src/lib/ConnectionBar.svelte`, `app/src/editor/backups.js` |
| Avisos en el teléfono y campana | `crates/capy-core/src/{push,notices,private_file}.rs`, `app/src-tauri/src/notices.rs`, `app/src/lib/push.js`, `app/src/notices/`, `app/src/settings/DeviceNotices.svelte` |
| Área visible y vista compacta | `app/src/lib/viewport.js`, `app/src/layout/PanelSwitcher.svelte`, `app/src/App.svelte` |
| Entrada táctil de la terminal | `app/src/terminal/{ime,touch}.js`, `app/src/terminal/TouchKeys.svelte` |
| Tests | `crates/capy-web/tests/integration.rs`, `app/src/lib/{web-transport,web-login,pwa,push,connection,platform,web-access,qr,qrScan,qrDecode,token-gate,viewport}.test.js`, `app/src/editor/backups.test.js`, `app/src/settings/{LinkedDevices,DeviceNotices}.test.js`, `app/src/notices/{notices,NoticeBell}.test.js`, `app/src/terminal/{ime,touch}.test.js`, `app/src/commands/availability.test.js` |
