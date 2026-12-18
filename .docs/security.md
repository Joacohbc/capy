# Seguridad

Modelo de amenazas: un solo usuario en su máquina. El riesgo no es un atacante en red sino **contenido no confiable que llega a capy** (repos clonados, notas ajenas, texto pegado, procesos de otro uid) y **acciones destructivas por error**.

## 1. Socket del daemon

Inyectar input en una terminal equivale a ejecutar código como el usuario.

- Carpeta `$XDG_RUNTIME_DIR/capy/` con `0700`, socket `0600`.
- Cada conexión se verifica con `SO_PEERCRED`: solo el mismo uid (`same_user` en `crates/capyd/src/main.rs`).
- `ui.sock` (foco de ventana y `capy pet …`) vive en la misma carpeta, con `0600` y el mismo control `SO_PEERCRED` (`askpass::same_user`). Acepta una línea de hasta 4 KB: `focus` o `pet <json>`. Los pedidos `pet` se validan en Rust (`capy_core::petctl`: versión, emotes de una lista fija, texto sin caracteres de control y de hasta 140 caracteres), tienen un tope de 20 por segundo y esperan la respuesta de la ventana 2 s como máximo. Lo que dice una mascota se muestra como texto plano, nunca como HTML. Solo mueven mascotas: no tocan archivos, terminales ni procesos. La CLI solo habla con un `ui.sock` servido por el mismo usuario (`SO_PEERCRED` también del lado cliente) y limpia caracteres de control de todo lo que imprime; la ventana no escucha si la carpeta del socket es de otro usuario o la pueden escribir otros (el caso `/tmp/capy-<uid>/` sin `XDG_RUNTIME_DIR`).
- El protocolo tiene tope de 16 MB por mensaje.

## 2. Ejecución de procesos

- **Nunca una cadena de shell.** `git`, `gh`, `docker`, `curl`, `code` y los `exec` de plugins se lanzan con `argv` (`std::process::Command`).
- Cuando algo **tiene** que ir a una shell (una terminal abierta por un plugin, un alias), los argumentos se citan con `shellQuote`.
- `plugin_exec` exige `exec:<programa>` en el manifiesto ([plugins.md §2](plugins.md#2-manifiesto-pluginjson)). Límite conocido: compara solo el basename de `argv[0]`, así que una ruta absoluta con ese nombre pasa (aceptable mientras los plugins sean propios, D5).
- Las variables que marcan a un agente padre se quitan del entorno de las shells y de los `exec` (`capy_core::env::scrub_agent_markers`, `is_inherited_agent_marker`).

## 3. Contenido no confiable

- **Markdown:** del HTML crudo solo pasan las etiquetas y atributos de maquetación de la lista blanca de `sanitizeHtml` (`app/src/viewers/markdown.js`: `p`, `div`, `img`, `a`, `br`, `details`, tablas…, con `align`, `width`, `height`, `alt`, `title`), como en los README de GitHub. Todo lo demás (`script`, `style`, `iframe`, `on*`, `style=`) se escapa o se descarta. La vista previa opcional con la API de GitHub (`POST /markdown`, activada manualmente por panel, tope de 400 KB y 4 MB de respuesta) pasa además por `sanitizeGithubHtml`, que elimina bloques `<script>`/`<style>`/`<iframe>`/`<svg>` y restringe etiquetas, atributos y clases a una lista blanca. `href` e `src` pasan solo con URL segura, y las imágenes las carga el visor (locales como blob, remotas solo `https`). Los enlaces `https` se abren en el navegador, nunca dentro del WebView. Los diagramas `mermaid` se cargan bajo demanda con `securityLevel: "strict"`, sin `bindFunctions` (sin callbacks ni scripts) y con topes por documento (`MAX_MERMAID = 30`, `MAX_MERMAID_CHARS = 32768`); el resaltado de código usa las gramáticas Lezer ya incluidas y solo emite estilos validados de `highlightSpecs`.
- **PDF:** `pdf.js` con `isEvalSupported: false`.
- **Vista previa de HTML (D46):** única excepción a la regla de no mostrar HTML crudo de archivos del usuario fuera de la lista blanca de `sanitizeHtml`. Un `.html` de un repositorio no es de confianza, así que el visor (`app/src/viewers/{html.js,HtmlViewer.svelte}`) lo aísla en capas:
  - `<iframe sandbox="">` con `srcdoc`: sin scripts, con origen opaco (no llega a `localStorage`, al token de `capy-web` ni a la IPC de Tauri), sin popups, sin formularios y sin navegar la ventana superior; `referrerpolicy="no-referrer"`.
  - El archivo se reconstruye con `DOMParser` (parseo inerte, no con expresiones regulares): se quitan todos los `<meta http-equiv>` (un `refresh` navegaría el marco y un CSP propio no debe pisar el nuestro), todos los `<base>` y `<link>` (sin prefetch ni hojas de estilo remotas) y todos los atributos `target`/`formtarget`.
  - Al principio de `<head>` se agregan un CSP `default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; media-src data:; form-action 'none'` (`PREVIEW_CSP`), así abrir un archivo no hace ninguna petición de red, y `<base target="_blank">`, que el sandbox bloquea: los enlaces no navegan.
  - Tope de 2 MB (`MAX_HTML_PREVIEW_BYTES`). Consecuencias aceptadas: las páginas que se arman con JavaScript quedan en blanco y las imágenes relativas no cargan.
  - Los archivos `.html` se abren en el editor; el visor solo aparece con «Vista previa».
- **Notas:** el zip se rechaza si tiene rutas absolutas o con `..`, supera 250 MB o 300 MB descomprimido, o más adjuntos de los permitidos. Los nombres de assets se validan (`is_plain_name`).
- **Plugins:** los archivos servidos por `capy-plugin://` (o `/capy-plugin/<clave>/` en `capy-web`) no pueden salir de la carpeta del plugin (`inside()`, después de decodificar `%xx`). En `capy-web` la ruta exige una clave aleatoria por arranque que solo recibe un WebSocket autenticado, porque `<script>` e `<img>` no pueden mandar el token.
- **Pegado en la terminal:** *bracketed paste*; pegar varias líneas en una shell sin soporte pide confirmación.
- **Imágenes pegadas en espacios SSH:** `term_paste_image` lee el portapapeles en Rust, codifica PNG (máximo 64 Mpx) y lo escribe con la misma operación que «Exportar prompt» en `/tmp/capy-prompts/` del servidor (privada, poda). La imagen nunca cruza el IPC; solo vuelve la ruta. Solo se activa con un agente detectado, para no escribirle una ruta a `vim` o a la shell.
- **Enlaces en la terminal:** la salida de la terminal no es de confianza. Un enlace solo se abre con `Ctrl`+clic, y con `Ctrl`+hover el tooltip muestra la URI real, porque el texto de un OSC 8 puede no coincidir con su destino. `https` y `http` pasan por `open_url`, que en Rust solo acepta `https` y `http` local. `file://` abre el editor de capy, nunca `xdg-open`, y solo sin host o con `localhost`. Cualquier otro esquema se rechaza con un aviso. El bloque de enlaces de cada frame tiene tope: `MAX_FRAME_LINKS` = 512 enlaces, `MAX_FRAME_LINK_BYTES` = 64 KB y 2 048 bytes por URI.
- **Pegado en la terminal:** el marcador de fin de bracketed paste se quita hasta que no quede ninguno (uno anidado no puede cerrar el pegado antes), y sin bracketed paste cualquier salto (`\n` o `\r`) pide confirmación.
- **Exportar prompt:** `/tmp/capy-prompts/` se crea `0700` y antes de escribir se exige que sea una carpeta real (no un symlink), del usuario y cerrada a otros; si otro usuario la creó primero, no se escribe nada. Cada export va a una carpeta nueva `0700` (nunca una existente) y `prompt.md` se crea `0600` con `O_NOFOLLOW`; `{{ASSETS}}/` solo se reemplaza cuando hay assets. Poda por cantidad y antigüedad. Enviar a un agente pide confirmación y no manda Enter.
- **Interfaz que sirve `capy-web`:** en una release solo se busca junto al binario o donde la instala `install.sh` (`<bin>/dist`, `<bin>/../share/capy/dist`, `$XDG_DATA_HOME` o `~/.local/share/capy/dist`), nunca relativa a la carpeta actual: lanzado dentro de un repo clonado, un `app/dist` de ese repo leería el token. El escritorio además lo lanza con la carpeta de trabajo en `$HOME`.
- **Abrir desde el escritorio:** la URL que llega a `xdg-open` (visible en `/proc` para otros usuarios) lleva un código de un solo uso (`#otk=`, 60 s, se pasa a `capy-web` por stdin), no el token; la página recibe el token en el `hello` por el WebSocket. «Copiar URL» sí da el token.
- **Al apagar `capy-web`:** deja de aceptar conexiones, borra las subidas de esa ejecución y, solo si ninguna otra instancia de `capy-web` tiene el lock compartido de `state/web/.lock`, el estado del navegador; la carpeta de copias de buffers sin guardar solo se borra si está vacía.
- **Subidas desde el navegador:** `capy-web` acepta archivos para agentes en `POST /capy-upload/<clave>`: la clave solo llega a un WebSocket autenticado, se comprueba la clave antes de leer el cuerpo, se exige `Origin` = `Host` (otra página local no puede subir aunque conozca la clave), a lo sumo 4 subidas a la vez, hasta 20 MiB con plazo de 120 s, nombre reducido a `[A-Za-z0-9._-]` sin punto inicial, y se escribe en una carpeta nueva `0700` de `/tmp/capy-prompts` con las mismas comprobaciones de dueño y permisos que «Exportar prompt». La ruta que se escribe en la terminal no puede inyectar nada en la shell.

## 4. Datos del usuario

- **Escrituras de archivos:** siempre con versión esperada y de forma atómica; borrar va a la papelera, nunca `rm`.
- **Git:** toda acción destructiva pide confirmación en rojo ([domain-model.md §4](domain-model.md#4-git)).
- **Estado corrupto:** un JSON de estado inválido se guarda como `.json.bak` y se arranca limpio.
- **Nombres de estado y tokens de nota** solo admiten `[A-Za-z0-9_-]` (sin rutas).

## 5. Actualizaciones

- Solo binarios de CI se actualizan (`CAPY_RELEASE`). La descarga se verifica con `sha256` antes de reemplazar ([releases.md](releases.md)).

## 6. Repositorio público

El repo `Joacohbc/capy` es público. **Nunca** commitear datos personales, rutas del equipo del autor ni referencias a repos privados. `TODO.capynote`, `devcontainer.config.json`, `.dc_*/` y `bench/results/` están en `.gitignore`.

## 7. Espacios remotos y transporte SSH

- **Sin inyección de argumentos:** `capy_core::ssh::parse_target` rechaza destinos vacíos, de más de 256 caracteres, con prefijo `-` o con caracteres de control/shell; todo comando `ssh` se lanza por `argv` con `--` antes del destino y `scrub_agent_markers`.
- **Askpass local:** `capy --askpass` habla con `$XDG_RUNTIME_DIR/capy/askpass.sock` (`0600`, verificado por `SO_PEERCRED` mismo `uid` y token aleatorio efímero `CAPY_ASKPASS_TOKEN`). Las contraseñas y frases de paso nunca se escriben en disco ni en logs.
- **Argumentos remotos citados:** OpenSSH une los argumentos remotos con espacios y se los pasa a la shell del servidor; `build_ssh_command` los cita (`quote_remote_arg`) para que una ruta con espacios o comillas no se parta ni se interprete.
- **Protección contra `fail2ban`:** los errores de autenticación o clave de host detienen la reconexión automática hasta una acción manual del usuario, tanto del daemon (`--stdio`) como del worker (`--workspace-stdio`, `ConnectError::fatal`).
- **Suscripciones de plugins acotadas:** `plugin_watch` exige el permiso `exec:<programa>` tanto del comando muestreado como del de `wake`, y `system` para las muestras de sistema; el muestreador solo acepta llamadas de lectura (`poll::pollable`), como máximo 64 suscripciones y un intervalo mínimo de 1 s.
- **Crear una nota nunca pisa un archivo:** `note_create` comprueba que el destino no exista también en un host SSH (antes, en remoto, sobrescribía sin avisar).
- **Sin procesos huérfanos en el servidor:** los comandos `exec` de plugins en el worker remoto llevan `PR_SET_PDEATHSIG(SIGKILL)`; si el worker termina (ventana cerrada, reconexión), mueren con él en vez de quedar colgados de PID 1.
- **Auto-bootstrap:** las descargas desde GitHub Releases se verifican con `sha256sum -c` y se instalan de forma atómica (`tmp + mv -f`) en `~/.local/bin/capyd`. Con la misma arquitectura se sube el propio `capyd` de esta build; tras instalar se repite la sonda y, si las versiones no coinciden (por ejemplo, un binario viejo en `~/.cache/capy/remote-bin`), la conexión falla con un mensaje claro en vez de reinstalar en cada intento.

## 8. Interfaz web (`capy-web`, D43)

- **Solo loopback por defecto:** escucha en `127.0.0.1:7474` y avisa en `stderr` si se enlaza fuera de loopback, porque no tiene TLS. Para acceso remoto: túnel SSH (`ssh -L 7474:127.0.0.1:7474 <host>`) un proxy TLS o los modos de acceso remoto del escritorio (abajo).
- **Acceso remoto desde el escritorio (D47, [web.md §5](web.md#5-acceso-remoto-desde-el-escritorio)):** el escritorio solo pasa a `capy-web` un `--bind` igual a `127.0.0.1` o a la IPv4 de Tailscale de la máquina (`100.64.0.0/10`, `bind_host`); cualquier otra dirección es un error. Los túneles apuntan siempre a `127.0.0.1` y se lanzan por `argv` (sin shell) con `scrub_agent_markers` y `PR_SET_PDEATHSIG`: mueren con capy y con **Detener**, y un túnel cuyo `capy-web` terminó se detiene. Nada arranca solo y capy no guarda credenciales de Tailscale ni de Cloudflare.
  - **Nunca público sin otra barrera:** no se usa `tailscale funnel` ni los túneles rápidos de Cloudflare (`trycloudflare`), porque dejarían la URL en internet con solo el token delante; un test de `capy_core::tunnel` lo comprueba sobre el `argv`. `tailscale serve` en primer plano sirve solo dentro del tailnet y borra su configuración al recibir `SIGINT`.
  - **Comprobación de Cloudflare Access:** con el túnel conectado, capy pide `https://<dominio>/` sin credenciales y sin seguir redirecciones (`curl --proto =https`). Solo una redirección a `/cdn-cgi/access/login` cuenta como protegido; un 2xx muestra un aviso rojo y oculta la URL hasta que el usuario pulsa «Usar igual (solo el token)». Se verifica que haya un login de Access delante, no qué permite su política. `capy-web` no valida la cabecera `Cf-Access-Jwt-Assertion`: si alguien llega a `127.0.0.1:<puerto>` por otro camino, lo que lo frena es el token.
  - **Validación de entradas:** el nombre del túnel (`[A-Za-z0-9._-]`, sin `-` ni `.` iniciales, para que no se lea como opción de `cloudflared`) y el dominio (etiquetas DNS en minúsculas, sin esquema, puerto, ruta ni IP) se validan en `capy_core::tunnel` antes de ir a un `argv` o una URL, y en `settings.js` (un valor inválido vuelve a `null`). Las salidas de `tailscale` y `cloudflared` se leen con parsers puros, líneas de hasta 4096 bytes; un enlace de «habilitar HTTPS» solo se ofrece si empieza con `https://login.tailscale.com/`.
  - **`Origin` = `Host`:** los dos proxies conservan el `Host` del navegador, así que la comprobación contra CSWSH no tiene excepciones (tests en `crates/capy-web/src/auth.rs`).
  - **Tailscale (IP):** HTTP plano, cifrado por WireGuard y alcanzable solo desde el tailnet; el navegador no lo considera contexto seguro, así que no funcionan la lectura del portapapeles (`Alt+V`) ni las notificaciones.
  - **QR:** **Mostrar QR** codifica la URL **con el token**; quien fotografíe la pantalla controla las terminales. Se genera localmente (`qrcode-generator`), sin servicios externos.
- **Token:** aleatorio de 256 bits (`getrandom`) o `CAPY_WEB_TOKEN`/`--token` validado (≥ 16 caracteres `[A-Za-z0-9_-]`, comparado en tiempo constante; `--token` avisa que queda visible en la lista de procesos). `capy-web` lo quita de su entorno al arrancar y `spawn_daemon` lo borra del de `capyd`, así que ninguna shell ni agente lo hereda. Se entrega en el fragmento (`/#token=…`), que no llega a servidores ni logs; la UI lo guarda en `localStorage`, que está aislado por origen con puerto.
- **Sin cookie:** los navegadores no separan cookies por puerto y `SameSite` trata todo `127.0.0.1` como el mismo sitio; una cookie con el token llegaría a cualquier servidor local (de un repo, de un agente, de otro usuario) que podría reutilizarla. Por eso el HTTP estático es público y solo el WebSocket pide el token.
- **WebSocket:** el upgrade de `/ws` exige que `Origin` coincida con `Host` (contra CSWSH) y el primer mensaje debe ser `{type:"auth", token}` en 10 s; si falla responde `denied` y cierra.
- **Cabeceras:** toda respuesta lleva `X-Frame-Options: DENY`, `Content-Security-Policy: frame-ancestors 'none'`, `X-Content-Type-Options: nosniff` y `Referrer-Policy: no-referrer` (otra página de `127.0.0.1` no puede enmarcar la UI).
- **Recursos:** la cabecera HTTP tiene un plazo total de 10 s; cada navegador tiene a lo sumo 8192 mensajes pendientes y 8 MiB en el buffer de escritura; si no lee, se lo desconecta (reconecta solo).
- **Archivos estáticos:** se resuelven con `canonicalize()` dentro de `dist/`; `..` y enlaces que salen de la carpeta dan 404.
- **Comandos:** solo los de `capy_host::REGISTRY` (D42); los de escritorio (SSH, notas, actualizaciones, apps locales) no existen en este transporte. Los argumentos se validan igual que en el escritorio.
- **Límites:** 128 conexiones, timeouts HTTP de 5 s, mensajes WS de hasta 16 MB, pool fijo de 16 workers y cola ordenada acotada por navegador; si se llenan, el comando responde error en vez de crecer sin tope. Pipes con `O_CLOEXEC` para no filtrar descriptores a los procesos hijos.
- **`capyd`:** cada navegador abre su conexión al socket `0600` de siempre (`SO_PEERCRED`); `capy-web` corre como el mismo usuario.
