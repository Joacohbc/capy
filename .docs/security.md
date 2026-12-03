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
- **Notas:** el zip se rechaza si tiene rutas absolutas o con `..`, supera 250 MB o 300 MB descomprimido, o más adjuntos de los permitidos. Los nombres de assets se validan (`is_plain_name`).
- **Plugins:** los archivos servidos por `capy-plugin://` no pueden salir de la carpeta del plugin (`inside()`).
- **Pegado en la terminal:** *bracketed paste*; pegar varias líneas en una shell sin soporte pide confirmación.
- **Imágenes pegadas en espacios SSH:** `term_paste_image` lee el portapapeles en Rust, codifica PNG (máximo 64 Mpx) y lo escribe con la misma operación que «Exportar prompt» en `/tmp/capy-prompts/` del servidor (`umask 077`, poda). La imagen nunca cruza el IPC; solo vuelve la ruta. Solo se activa con un agente detectado, para no escribirle una ruta a `vim` o a la shell.
- **Enlaces en la terminal:** la salida de la terminal no es de confianza. Un enlace solo se abre con `Ctrl`+clic, y con `Ctrl`+hover el tooltip muestra la URI real, porque el texto de un OSC 8 puede no coincidir con su destino. `https` y `http` pasan por `open_url`, que en Rust solo acepta `https` y `http` local. `file://` abre el editor de capy, nunca `xdg-open`, y solo sin host o con `localhost`. Cualquier otro esquema se rechaza con un aviso. El bloque de enlaces de cada frame tiene tope: `MAX_FRAME_LINKS` = 512 enlaces, `MAX_FRAME_LINK_BYTES` = 64 KB y 2 048 bytes por URI.
- **Exportar prompt:** `umask 077` en `/tmp/capy-prompts/` y poda por cantidad y antigüedad. Enviar a un agente pide confirmación y no manda Enter.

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
