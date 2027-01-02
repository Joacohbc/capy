# Manual de uso de capy

Referencia detallada de instalación avanzada, CLI, atajos, configuración y funciones de capy. Para una introducción breve, consulta [`README.es.md`](../README.es.md) o [`README.md`](../README.md).

## Instalación, desinstalación y CLI

### Instalación y dependencias

```bash
curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh
```

Descarga el último release, verifica el `sha256`, instala `capy` y `capyd` en `~/.local/bin` y agrega una entrada en el menú de aplicaciones. Volver a ejecutarlo actualiza: un `capyd` en marcha sigue con la versión anterior hasta que se reinicia. Variables: `CAPY_VERSION=v0.2.0` para una versión puntual y `CAPY_BIN_DIR` para otra carpeta.

El script revisa las dependencias y nunca usa `sudo`; si falta algo, muestra el comando para instalarlo (`apt`, `dnf` o `pacman`). `… | sh -s -- --check` solo realiza la revisión, también la de las skills.

| Tipo | Qué | Si falta |
| --- | --- | --- |
| Necesarias | `libwebkit2gtk-4.1` y las librerías que trae (GTK 3, libsoup 3); `tar`, `sha256sum` y `curl` (o `gh`) | No instala nada. `CAPY_SKIP_DEPS=1` instala igual |
| Recomendadas | `git` (cliente git, historial de notas), `curl` (actualizaciones), `xdg-open` (enlaces y archivos), `fc-list` (fuentes en Ajustes) | Avisa |
| Opcionales | `docker` (plugin Docker), `df` (discos del plugin System), `node` (plugin AI Usage), `gh` (checkout de PRs), `code` («Abrir en VS Code») | Avisa |

### Skills para tus agentes

```bash
curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh -s -- --skills
```

Instala o actualiza capy y enlaza sus skills (`capy-ui`, `capy-bus`, `capy-move-to-machine` y `pet-creator`) en `~/.agents/skills` (Codex, opencode y Antigravity) y `~/.claude/skills` (Claude Code). Sin `--skills` no toca esas carpetas, salvo para cambiar el enlace de una skill de capy que cambió de nombre.

- **Al día:** los enlaces apuntan a `~/.local/share/capy/skills`, que se reemplaza con cada instalación y cada actualización automática. Si una versión trae una skill nueva, repite `--skills` para enlazarla. Si una desaparece, `--skills` quita su enlace. `capy-delegate` ahora se llama `capy-move-to-machine`: donde la tenías enlazada, cualquier actualización cambia el enlace sola, y el trabajo que ya habías enviado vuelve igual.
- **Lo tuyo no se toca:** una carpeta, un archivo o un enlace tuyo con el nombre de una skill (por ejemplo, a tu copia del repositorio) queda como está, y el script lo dice.
- **Comprobar:** `… | sh -s -- --check` muestra cada skill en cada carpeta: enlazada (`linked`), sin enlazar (`not linked`), con el enlace roto (`broken link`) o ajena (`not capy's`).
- `--web` no instala skills, y solo se admite una opción por ejecución.

### Desinstalar

```bash
sh ~/.local/share/capy/uninstall.sh            # o: curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/uninstall.sh | sh
```

Sin opciones borra `capy`, `capyd`, la entrada de menú, los íconos, las skills con los enlaces que `--skills` creó y la caché de binarios para servidores SSH (`~/.cache/capy`), y conserva `~/.config/capy` y `~/.local/state/capy`. Si capy está abierto, se detiene y pide `--stop`, porque cerrar `capyd` cierra todas las terminales y agentes. `--dry-run` muestra lo que borraría sin tocar nada.

Para que no quede **nada** de capy en este equipo:

```bash
sh ~/.local/share/capy/uninstall.sh --stop --purge
```

`--purge` además borra:

- ajustes (`~/.config/capy`);
- estado: workspace, backups de archivos sin guardar, staging de notas y terminales guardadas (`~/.local/state/capy`);
- sockets (`$XDG_RUNTIME_DIR/capy`);
- las conexiones SSH maestras de los espacios remotos;
- los prompts exportados (`/tmp/capy-prompts`).

Los archivos de tus proyectos y las notas (`.carpi` y `.capynote`) que guardaste en ellos no se tocan.

**En un servidor SSH** capy solo instala `~/.local/bin/capyd`. Ese `capyd` mantiene vivas las terminales del espacio remoto y guarda su estado en `~/.local/state/capy`. Para limpiarlo, desinstala **primero** cada servidor, desde este equipo y antes de desinstalar capy en local (el script se borra al desinstalar):

```bash
sh ~/.local/share/capy/uninstall.sh --remote mi-servidor --stop --purge
```

`--remote HOST` ejecuta el mismo script en el servidor por SSH, con el mismo alias o `usuario@host` que usas en capy, y no cambia nada en este equipo. `--stop` cierra el `capyd` remoto y sus terminales. Con `--dry-run` muestra antes lo que borraría allá. Si ya no tienes el script en local, copia `uninstall.sh` al servidor y ejecútalo ahí con `sh uninstall.sh --stop --purge`.

### Línea de comandos y atajos del sistema

```bash
capy                           # abre una ventana nueva
capy --focus                   # trae al frente la ventana de capy abierta (aunque esté minimizada); si no hay ninguna, abre una
capy --version
capy pet list                  # mascotas de la ventana abierta (* la vinculada a esta terminal)
capy pet say "listo el build"  # globo de texto sobre la mascota
capy pet emote happy           # happy | jump | sit | sleep | wake
capy pet link --pet Lola       # Lola sigue al agente de esta terminal (unlink la suelta)
```

`capy pet` sirve para que un agente avise algo a través de su mascota. Sin `--pet`, usa la mascota vinculada a la terminal o la única que hay. Solo funciona en terminales locales.

`capy ui` y `capy mcp` controlan la ventana desde scripts y agentes: ver [Mostrar cosas en capy](#mostrar-cosas-en-capy-desde-un-agente-o-un-script).

`--resume` es sinónimo de `--focus`. Para dos atajos de teclado (en Cinnamon: Configuración -> Teclado -> Atajos -> Atajos personalizados), uno con `~/.local/bin/capy` para abrir otra ventana y otro con `~/.local/bin/capy --focus` para volver a la que ya estaba.

### Ícono de la aplicación

En Ajustes -> Apariencia -> «Ícono de la app» se elige entre Asoma (por defecto), Onsen y Yuzu. Cambia el ícono de la ventana y, si capy se instaló con `install.sh`, también el del menú y el panel del escritorio (algunos paneles lo muestran solo después de reabrir la app).

### Actualizaciones

Los binarios de los releases buscan una versión nueva al abrir y cada 6 horas. Por defecto la instalan solos (mismo reemplazo que `install.sh`) y en la barra de estado aparece «Reiniciar para vX»: reinicia la ventana y las terminales siguen abiertas. Si hay archivos sin guardar, los nombra y ofrece «Guardar y reiniciar». Si la versión nueva cambia el protocolo con `capyd`, avisa antes que al reiniciar se cierran las terminales. `"updates.mode"` en `settings.json` (o Ajustes -> Actualizaciones): `"notify"` solo avisa, `"off"` no busca. La paleta tiene «capy: buscar actualizaciones» y «capy: reiniciar», que funciona siempre, haya o no una versión nueva. Una compilación local (`cargo build`) nunca se actualiza sola.

### Variables de entorno

| Variable | Efecto |
| --- | --- |
| `CAPY_GPU_COMPOSITING=1` | Reactiva el compositing acelerado de WebKit (desactivado por defecto: ~100 MB menos con NVIDIA) |
| `CAPY_BENCH=1` | Imprime marcas de tiempo para `bench/` |

## Interfaz web (`capy-web`)

Para seguir desde otro equipo (Windows, otra laptop, una tablet, un teléfono) lo que corre en una máquina Linux, sin instalar la app nativa. `capy-web` nunca corre solo: se enciende cuando lo pides.

- **Desde la app de escritorio:** el menú del globo en la barra superior (encendido mientras corre) → **Abrir en un navegador** o la paleta -> **capy-web: abrir esta máquina en un navegador…**. Lo inicia (puerto `7474`; si está ocupado, por ejemplo por el `capy-web` de otro capy, el siguiente libre hasta `7483`), muestra la URL con el token para copiarla, **Abrir** la abre en el navegador con un código de un solo uso (el token no pasa por la línea de comandos), y **Detener** lo apaga. También se apaga al cerrar capy. Lanzado desde la app, `capy-web` solo responde en la dirección exacta que muestra el diálogo (por ejemplo `http://127.0.0.1:7474`, no `http://localhost:7474`) y, con un túnel conectado, solo por ese túnel: la página abierta por otro camino deja de funcionar.
- **Abrirlo desde otro equipo sin túnel SSH:** arriba del diálogo del globo eliges el acceso en tres pestañas: **Local (túnel SSH)**, **Tailscale** y **Cloudflare**; dentro de Tailscale eliges **HTTPS (tailscale serve)** o **IP de Tailscale (HTTP)**. El diálogo arranca `capy-web` en local enseguida y busca Tailscale y `cloudflared` en segundo plano; los modos que la máquina no puede usar aparecen desactivados y una línea tenue debajo del selector dice por qué; si falta Tailscale o `cloudflared`, **Cómo instalarlo** abre su página de descarga. Elegir una pestaña no conecta nada: el túnel (o la IP de Tailscale) se abre solo al pulsar **Conectar**, y cambiar de pestaña cierra el que estaba activo. La elección se recuerda (`"web.access"`, también en Ajustes -> capy-web) y se selecciona al volver a abrir el diálogo, sin conectar. Lo que escribes para Cloudflare (túnel, dominio, correos) no va a `settings.json`: se guarda en el llavero del sistema (GNOME Keyring o KWallet) al pulsar **Conectar**; si no hay llavero, el diálogo lo avisa y conecta igual, sin guardarlo.
- **Dispositivos vinculados:** un navegador o teléfono se vincula la primera vez que entra con la URL o el QR, y después entra solo, también tras reiniciar capy, mientras uses la misma dirección. **Ajustes → Dispositivos vinculados** muestra cada uno con su último uso, y **Revocar** lo desconecta enseguida: no vuelve con la URL que tenía, solo con un QR nuevo (o con **Copiar enlace de un solo uso**, junto al QR, si ese equipo no tiene cámara). Cada acceso vence a los 90 días (puedes elegir de 1 a 365 en **Días que dura cada acceso**), y la lista dice cuándo; después se vincula otra vez. **Revocar todos** desconecta todos los navegadores y cambia la URL: úsalo si perdiste un teléfono o no sabes quién tiene la URL. El túnel rápido de Cloudflare no vincula, porque su dirección cambia.
- **Instalarlo como app:** en Android, menú de Chrome → **Instalar app**; en iPhone, Safari → **Compartir** → **Agregar a inicio**. Se abre a pantalla completa y con su ícono. En iPhone hay que vincularla una vez desde la app instalada, porque no comparte datos con Safari.
- **Sin conexión:** si capy no responde, la app lo dice y entra sola cuando vuelve. Si terminó la sesión de Cloudflare Access, ofrece **Iniciar sesión**.
- **Avisos en el teléfono:** en el teléfono, **Ajustes → Dispositivos vinculados → Recibir avisos en este dispositivo**, y **Probar** para comprobarlo. Llegan los avisos y preguntas de los agentes aunque la app esté cerrada, mientras capy siga abierto en la computadora; si quieres, también cuando un agente termina o te espera. Hace falta HTTPS y, en iPhone, la app instalada.
- **Campana:** en la barra de pestañas, aquí y en el teléfono, guarda los últimos 100 avisos. Al pulsar uno vas a su pestaña; **Vaciar** los borra en todos tus dispositivos.
  - **Local (túnel SSH):** como siempre, solo en esta máquina o con `ssh -L`.
  - **Tailscale -> HTTPS (tailscale serve):** URL `https://<máquina>.<tailnet>.ts.net:7474/` para cualquier equipo de tu tailnet (corre `tailscale serve` mientras `capy-web` está activo). Si falta habilitar HTTPS en el tailnet, el diálogo da el enlace; si falta permiso, el comando `sudo tailscale set --operator=$USER` para copiar.
  - **Tailscale -> IP de Tailscale (HTTP):** `capy-web` escucha en la IP `100.x` que informa Tailscale. Funciona sin HTTPS, pero el navegador no lo considera seguro: no funcionan `Alt+V` ni las notificaciones. Mejor usa HTTPS (tailscale serve).
  - **Cloudflare:** según `cloudflared`, hay dos variantes. Con sesión (`cloudflared tunnel login`) eliges entre **Dominio propio (Access)**, la recomendada, y **Túnel rápido (experimental)**; sin sesión solo está el túnel rápido. Elegir la pestaña Cloudflare vuelve a buscar la sesión, así que un `cloudflared tunnel login` hecho con el diálogo abierto se nota sin cerrarlo.
    - **Dominio propio (Access):** eliges el subdominio y la zona (por ejemplo `capy` y `example.com`; capy lee tus zonas con la sesión de `cloudflared`) y el nombre del túnel (por defecto `capy`), y pulsas **Conectar**. capy crea el túnel si no existe y apunta el dominio a él (`cloudflared tunnel route dns`); nunca reemplaza un registro DNS que ya tengas, y solo acepta subdominios de tus zonas. Lo único que tienes que hacer a mano es crear en Zero Trust una aplicación de Cloudflare Access para ese dominio, con una política que solo te deje entrar a ti (**Abrir Zero Trust**). capy sirve `capy-web` solo en ese dominio (cualquier otro que apunte al túnel responde 404) y, al conectar, comprueba que el dominio pida el login de Access. Si responde sin Access, cierra el túnel y muestra un aviso rojo: crea la aplicación de Access y pulsa **Reintentar**, o pulsa **Usar igual (solo el token)** para abrirlo de todos modos, protegido solo por el token. Si capy no puede leer tus zonas, escribe el dominio completo.
    - **Sin sesión:** **Usar un dominio propio (túnel con nombre y Access)** muestra los 3 pasos: `cloudflared tunnel login` para copiar (abre Cloudflare en el navegador para elegir tu dominio), el túnel y el DNS que capy hace al conectar, y la aplicación de Access. Tras iniciar sesión, pulsa **Comprobar de nuevo**.
    - **Túnel rápido (experimental):** no hace falta dominio. capy abre un túnel en `https://<aleatorio>.trycloudflare.com`, con una URL distinta cada vez. **Correos permitidos** es opcional: con correos (`alice@example.com`, o `*@example.com` para todo un dominio; separados por comas, hasta 20) Cloudflare envía un código de un solo uso a quien intente entrar y solo deja pasar a esos correos; si el túnel responde sin pedir el código, capy lo cierra. Hoy Cloudflare corta esa sesión a los pocos segundos de iniciarla, así que recargar, abrir otra pestaña o reconectar vuelve a pedir el código (por eso es experimental). Sin correos, el botón es el rojo **Conectar sin correo (solo el token)**: el túnel queda público y solo el token protege `capy-web`; ciérralo en cuanto termines. **Limitaciones del túnel rápido** lista el resto (200 peticiones simultáneas, sin garantía de disponibilidad, solo código por correo). Necesita `cloudflared` 2026.9.2 o posterior; con una versión anterior el diálogo pide actualizarlo (**Cómo instalarlo**) o iniciar sesión.
  - **Mostrar QR** dibuja un código QR para abrir capy desde el teléfono. Sirve una sola vez y cambia cada 40 segundos; una foto deja de servir al minuto. El de un puerto de desarrollo es solo su dirección, y no cambia.
  - **Conectar un teléfono con un clic:** el menú del globo → **Conectar un teléfono (QR)** (aparece cuando ya elegiste un modo de acceso), o la paleta -> **capy-web: conectar un teléfono…**. Conecta con el último modo que usaste y muestra el QR. Un túnel público sin correo ni Access sigue pidiendo la confirmación en rojo.
  - **Escanear QR:** en la página **Abrir capy** del teléfono, lee con la cámara el QR que muestra el escritorio. Úsalo al volver del inicio de sesión de Cloudflare y la primera vez que abres la app instalada en un iPhone. Necesita HTTPS y permiso de cámara.
  - **Token aparte (Cloudflare):** al volver del inicio de sesión de Cloudflare (Access o el código por correo), la URL llega sin el `#token`. Por eso, con el túnel de Cloudflare conectado, el diálogo muestra también el token solo, con **Copiar token**. La página, al no tener token, muestra **Abrir capy**, con **Escanear QR** y un campo donde pegar la URL completa o solo el token; lo guarda en ese navegador y entra sin recargar la página (recargar te haría pasar otra vez por el inicio de sesión de Cloudflare). Lo mismo aparece si el token guardado ya no sirve. Si la página no logra conectarse con `capy-web` (por ejemplo, porque venció la sesión de Cloudflare o `capy-web` se detuvo) o no puede cargarse, muestra el motivo y un botón **Recargar** en vez de quedar en negro.
  - **Cerrar el túnel** vuelve a Local. Al salir de cualquier modo remoto `capy-web` se reinicia con un token nuevo, así que la URL que compartiste deja de funcionar. Los dispositivos vinculados siguen en la lista hasta que los revoques.
  - **Detener** apaga `capy-web` y su túnel (también si estaba conectando); los dos se apagan también al cerrar capy. capy nunca publica la URL con `tailscale funnel`, solo abre un túnel rápido de Cloudflare sin correos si lo confirmas en rojo, y no guarda tus credenciales. Detalle en [web.md §5](web.md#5-acceso-remoto-desde-el-escritorio).
- **Al apagarse** (Detener, `Ctrl+C` o al cerrar capy) borra lo que dejó: los archivos subidos en esa sesión y el estado propio del navegador (`~/.local/state/capy/web/`). Las copias de archivos sin guardar del navegador se conservan, y los Spaces y las terminales no se tocan. El token de la sesión muere con el proceso; los dispositivos vinculados siguen en la lista.
- **Desde la consola:** el instalador deja `capy-web` junto a `capy` en `~/.local/bin`; ejecuta `capy-web` (y `Ctrl+C` para detenerlo). `capy-web --help` explica las opciones, variables de entorno, cómo abrirlo desde otro equipo y qué borra al apagarse.
- **En una máquina sin la app (una Raspberry Pi, un servidor):** `curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh -s -- --web` instala solo `capy-web` (x86_64 o aarch64); después ejecuta `capy-web`. O a mano:

1. Descomprime `capy-web-<versión>-linux-<arch>.tar.gz` (trae `capy-web`, `capyd` y la interfaz en `dist/`) y ejecuta:
   ```bash
   ./capy-web
   ```
   Opciones: `--bind <addr>` (`127.0.0.1`), `--port <puerto>` (`7474`), `--dist <carpeta>`, `--socket <ruta>` del `capyd`, `--origin <url>` (solo responde a ese origen; la app de escritorio lo usa); `CAPY_WEB_TOKEN` fija el token (si no, genera uno).
2. Desde el otro equipo abre un túnel: `ssh -L 7474:127.0.0.1:7474 <usuario>@<host>`.
3. Abre la URL `http://127.0.0.1:7474/#token=…` que imprime `capy-web`. El navegador queda vinculado para ese puerto y la dirección queda limpia.

Las terminales y los Spaces son los mismos que los del escritorio de esa máquina (los Spaces se sincronizan entre los dos). Para ver una terminal que no tiene panel en el navegador (por ejemplo, una que abriste en otra ventana), usa el botón `>_` junto al `+` de las pestañas (o la paleta -> **Terminal: abrir una sesión en curso…**), o haz clic en su agente en la lista de agentes. Para cerrarlas todas de una vez, usa el botón rojo **Cerrar todas (N)** de la lista del botón `>_` (o la paleta -> **Terminal: cerrar las sesiones en curso sin panel…**). Si se corta la red, la página se reconecta sola y vuelve a adjuntar las terminales. En el navegador no están los espacios SSH, las notas, las actualizaciones, «Abrir en VS Code» ni el lanzador de navegadores; los módulos laterales y las mascotas sí. En el navegador no se asignan los atajos que el navegador se reserva (`Ctrl+W`, `Ctrl+T`, `Ctrl+Tab`, `Ctrl+1…9`…): esas acciones están en la paleta. En la terminal se copia con `Alt+C` (o «Terminal: copiar la selección» en la paleta) y se pega con el `Ctrl+Shift+V` del navegador o con `Alt+V`. Para darle una imagen o un archivo a un agente: pégala, suéltalo sobre la terminal o usa el clip de la cabecera del panel; se sube a la máquina y su ruta queda escrita en la terminal. Para recibir avisos de agentes: paleta -> «Notificaciones: avisarme en este navegador…». Detalle en `.docs/web.md`.

### Desde un teléfono

Abre la misma URL, por ejemplo con el QR del diálogo del globo. En una pantalla chica capy muestra un panel a la vez:

- **Moverte:** si la pestaña tiene varios paneles, la fila bajo las pestañas elige cuál ver. El logo abre los espacios y agentes; los íconos de archivos y de git abren esas barras sobre el panel. Se cierran al tocar fuera. Esta vista no cambia la disposición de paneles del escritorio, pero los archivos que abras y el panel que elijas sí se comparten.
- **Escribir:** toca la terminal para abrir el teclado; la app se ajusta para que no tape lo que escribes. Arrastra un dedo para desplazarte.
- **Barra de teclas:** bajo la terminal están Esc, Tab, Ctrl, flechas, Enter, Alt, `^C`, Shift+Tab y Pegar. Ctrl y Alt se aplican a la tecla siguiente: toca Ctrl y luego `r` para `Ctrl+R`. Funciona también con el teclado cerrado, útil para responder el menú de un agente.
- **Pegar:** el botón necesita HTTPS (Tailscale con HTTPS o Cloudflare). Con la IP de Tailscale por HTTP, usa el pegado de tu teclado.
- **Tamaño de la terminal:** mientras escribes en el teléfono, esa terminal toma su tamaño y en el escritorio se ve angosta. Vuelve al tamaño del escritorio cuando escribes allí.

En una tablet a pantalla completa se mantiene la vista normal, con la barra de teclas y los mismos gestos.

## Terminales persistentes

`capy` no es dueño de las terminales: las crea `capyd`, un daemon que la UI lanza sola la primera vez (socket en `$XDG_RUNTIME_DIR/capy/capyd.sock`, permisos `0600`, solo tu usuario). Si cierras o se cuelga la UI, las terminales y los agentes siguen corriendo; al reabrir, `capy` se reconecta con su contenido. El daemon se apaga solo tras 60 s sin terminales ni clientes.

Una misma terminal puede estar abierta en varios clientes a la vez (dos equipos contra el mismo servidor SSH, o el escritorio y `capy-web`): todos ven la misma salida, el scroll y la selección son compartidos, y la terminal toma el tamaño del último cliente que escribió en ella o la abrió ([daemon.md §4.1](daemon.md#41-varios-clientes-en-una-sesión)).

Al apagarse el sistema (`SIGTERM`/`SIGINT`/`SIGHUP`) o periódicamente mientras corren, `capyd` guarda en una única carpeta (`~/.local/state/capy/terminals/`, modo `0700`/`0600`) tanto el `conversation ID` de los agentes activos (`claude`, `agy`, `codex`, `opencode`, capturando también el comando de reanudación impreso al enviar `Ctrl+C`) como la salida ANSI de cada consola (hasta 2 000 líneas / 512 KB). Al volver a abrir `capy`:

- Los paneles que tenían un agente ofrecen **Retomar `<agente>`** (o **Nueva shell**). El agente se retoma dentro de tu shell de login, con el mismo entorno que si lo abrieras a mano, y al salir de él queda la shell.
- Las consolas restauran su salida anterior antes del prompt (desactivable con `"terminal.restoreScrollback": false`).
- Todo el caché se puede limpiar desde la paleta (**Terminal: limpiar historial guardado**) o borrando `~/.local/state/capy/terminals/`.

| Atajo en la terminal | Acción |
| --- | --- |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copiar selección / pegar (pegado seguro con *bracketed paste*) |
| `Ctrl+V` con una imagen copiada (agente en un espacio SSH) | Sube la imagen al servidor (`/tmp/capy-prompts/`) y pega su ruta, porque el agente remoto no puede leer tu portapapeles |
| Clic / doble clic / triple clic + arrastrar | Seleccionar caracteres / palabras / líneas |
| Rueda, `Shift+PgUp/PgDn` | Historial (10 000 líneas) |
| `Shift` + clic | Seleccionar aunque la app capture el mouse (vim, htop) |
| `Ctrl` + clic sobre un enlace | Abrir el enlace: los `https://` (y `http://localhost:puerto`) en un [panel de navegador](#paleta-ctrlshiftp), los `file://` locales en el editor de capy. Reconoce los enlaces OSC 8 que imprimen Claude Code y otras CLI y las URL escritas como texto; con `Ctrl` apretado el enlace se subraya al pasar el mouse y un tooltip muestra a dónde va |

Si una app pide seguimiento del mouse (modos 1002/1003, como Claude Code), capy le reenvía el movimiento del puntero para que pueda resaltar lo que hay debajo. Los enlaces OSC 8 necesitan un `capyd` de esta versión o posterior; con uno anterior solo se detectan las URL escritas como texto.

## Paneles, pestañas y espacios

Cada **espacio** tiene pestañas, y cada pestaña un árbol de paneles. Una terminal nueva parte el panel enfocado por su lado más largo. Todo (espacios, pestañas, splits, tamaños y terminales vivas) se restaura al reabrir.

| Atajo | Acción |
| --- | --- |
| `Alt+←↓↑→` / `Alt+Shift+←↓↑→` | Enfocar / intercambiar panel |
| `Alt+N` / ``Ctrl+` `` / `Alt+Shift+Enter` | Nueva terminal / duplicar en la carpeta actual (`Alt+Enter` queda para la terminal: Claude Code lo usa para saltar de línea) |
| `Alt+Shift+Backspace` | Cerrar panel |
| `Alt+\` | Maximizar el panel |
| `Ctrl+rueda` sobre un panel | Agrandar o achicar el texto de esa terminal o editor; también con «− 100% +» en su header (clic en el % vuelve a 100%) |
| `Alt+=` | Modo resize: las flechas mueven el borde; `Esc`/`Enter` salen |
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Shift+T` | Nueva / cerrar / reabrir pestaña |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Pestaña por uso reciente |
| `Ctrl+1..9` | Ir a la pestaña N (`9` = última) |
| `Ctrl+Shift+N` / `Ctrl+PgUp/PgDn` | Nuevo espacio desde carpeta / cambiar de espacio |
| `Ctrl+Shift+B` | Mostrar u ocultar la barra de espacios |
| `Ctrl+Shift+M` | Alternar modo Editor (explorador fijo) / Normal (explorador ocultable) |
| `Ctrl+Alt+Shift+K` | Passthrough: todas las teclas van a la terminal |

**Nueva pestaña con un agente:** el botón «+» de la barra de pestañas abre un menú: **Terminal** (una shell, como `Ctrl+T`), los agentes que ya se usaron en esta máquina (el más reciente primero) y **Más agentes…**, que despliega el resto de los configurados. Solo aparecen los agentes cuyo programa está instalado en la máquina del espacio (en el PATH o en las carpetas de instaladores de usuario: `~/.local/bin`, `~/.cargo/bin`, `~/.bun/bin`, `~/.volta/bin`, `~/.opencode/bin`, `~/.npm-global/bin`, pnpm, `/usr/local/bin`, nvm y fnm); si capy no puede consultarlo, los muestra todos. Si todavía no se usó ninguno, el menú muestra todos los instalados directamente. Elegir un agente abre una pestaña nueva en la carpeta del espacio y escribe su comando en tu shell de login, igual que **Retomar**: usa el PATH de tu perfil de shell y al salir del agente queda la shell. La lista de usados es por máquina (este equipo o cada servidor SSH, hasta 12 agentes) y se actualiza al lanzar un agente desde el menú o cuando capy detecta uno en una terminal. `Ctrl+T` y **Pestaña: nueva** siguen abriendo una terminal sin menú. El comando y la visibilidad de cada agente se configuran en [`agents.json`](#agentes).

**Cerrar con un agente en ejecución:** cerrar una pestaña o un panel con un agente dentro (esté trabajando o en espera) pide confirmación antes de detenerlo; `Esc` cancela. Si el agente ya terminó y quedó la shell, se cierra sin preguntar.

**Panel flotante:** el botón «Dejar flotante» del header saca el panel del layout y lo pone encima, como una ventana: se mueve arrastrando el header y se redimensiona desde la esquina inferior derecha. El mismo botón lo devuelve a su lugar. La posición se guarda con la pestaña. Si se cierran todos los paneles fijos, los flotantes vuelven al layout.

**Mover paneles arrastrando el header:** soltarlo sobre otro panel lo pone a ese lado (izquierda, derecha, arriba o abajo, según el borde más cercano), y en el centro los intercambia. Soltarlo sobre una pestaña lo lleva a esa pestaña, sobre «+» abre una pestaña nueva con él, y sobre un espacio de la barra lateral lo lleva a la pestaña activa de ese espacio. Mientras se arrastra se resalta el destino. Las terminales conservan su sesión. Una pestaña que queda vacía se cierra, y un espacio sin pestañas recibe una terminal nueva.

**Fijar paneles a un costado:** un panel fijado queda a la derecha mientras cambias de pestaña; por ejemplo, un agente que quieres seguir mirando. Para fijarlo, usa el botón «Mover a…» de su header y elige **Fijar en la barra lateral**, o arrástralo hasta la barra o hasta el botón **Fijado**. Cada espacio tiene su barra, que admite varios paneles divididos.

- El botón **Fijado**, arriba a la derecha, la muestra u oculta; aparece solo si hay algo fijado. En la paleta: **Espacio: mostrar u ocultar la barra fijada**. Oculta, sus terminales y agentes siguen, y sus avisos llegan.
- El borde izquierdo de la barra cambia su ancho, y `Alt+←/→` pasa de la pestaña a la barra y vuelve.
- Los archivos que abres desde la barra van a la pestaña activa. Al cerrar o sacar su último panel, la barra desaparece.

**Mover a…:** el mismo botón, el menú «...» de un panel angosto y **Panel: mover a…** en la paleta también llevan el panel a una pestaña nueva o a otra pestaña del espacio. Se elige con `↑`/`↓` y `Enter`; `Esc` cierra.

**Paneles angostos:** por debajo de unos 340 px de ancho, los botones del header se juntan en un menú «...» y se ocultan la carpeta y el zoom (que vuelve a aparecer si no está en 100%). Sigue funcionando `Ctrl+rueda`. En los visores y las notas, que tienen botones propios en el header, se pliega por pasos según lo que haga falta para que entre en una línea: primero las acciones quedan solo con ícono, después los botones del panel pasan a «...» y al final se ocultan deshacer/rehacer. En una nota angosta el título pasa a su propia fila y la barra de formato queda en una sola fila que se desplaza de costado (también con la rueda).

Los atajos se buscan por **tecla física**, así funcionan igual con teclado US o ES.

### `~/.config/capy/keys.json`

Se recarga al guardar. Cada entrada reemplaza o, con `"-"`, desactiva un atajo:

```json
{
  "alt+z": "pane.zoom",
  "ctrl+w": "-"
}
```

También acepta `{ "bindings": [{ "key": "...", "command": "...", "when": "resizeMode" }] }`. `Ctrl+W` cierra pestaña también dentro de la terminal; si lo usas para borrar palabras en la shell, desactívalo con `"ctrl+w": "-"`.

## Paleta `Ctrl+Shift+P`

| Prefijo | Modo |
| --- | --- |
| *(nada)* | Comandos, con su atajo y ordenados por uso reciente |
| `@` (`Ctrl+Shift+O`) | Cambiar de espacio o pestaña; `@s` filtra espacios, `@t` filtra pestañas (con un espacio detrás para buscar) y `Tab` alterna All / Spaces / Tabs |
| `>` (`Ctrl+Shift+R`) | Ejecutar un alias de `aliases.json` o lo que escribas en una terminal nueva |
| `/` o `~` | Archivos y rutas |

**Abrir una página** (paleta -> «Panel web: abrir una página…», o el botón **Web** de **Ports**, que solo está en la app de escritorio): un diálogo donde eliges entre las opciones siguientes. En `capy-web` solo está la del panel:

- **En un panel** (por defecto): dentro de capy, como se explica abajo.
- **En una ventana:** una ventana de tu navegador solo con esa página, sin pestañas ni barra de direcciones. `Ctrl+Enter` la abre así sin cambiar de opción y, si escribiste un nombre, también la guarda.
- **En tu navegador:** con sus pestañas; sin dirección, abre solo el navegador.

Si no escribes nada, propone el enlace del portapapeles, y ofrece los puertos HTTP activos. Para la ventana y para tu navegador puedes elegir el perfil, o una sesión limpia; capy recuerda el último que elegiste en cada dominio (`github.com` y `www.github.com` cuentan como el mismo) y, para uno nuevo, el último en general. Una sesión limpia no se recuerda.

**Enlaces:** lo que sigues desde una terminal, el editor, Markdown, una nota, el chat o una respuesta se abre en un panel al lado, o en el panel del espacio que ya muestra esa dirección. Un enlace pegado en la paleta (`https://…` o `localhost:puerto`) ofrece primero el panel y después tu navegador. Un `http://` de otra máquina no puede ir en un panel: capy abre el diálogo para elegir tu navegador. Sin ningún navegador Chromium instalado, y en `capy-web`, los enlaces se abren como siempre, fuera de capy. Una dirección de más de 2048 caracteres no se reconoce como enlace en el texto del editor ni de la terminal.

**Navegador en un panel** (un enlace, el diálogo anterior, o, en la app de escritorio, el botón de panel de un puerto HTTP en **Ports**): muestra dentro de capy una página `https://` o `http://localhost` con un navegador Chromium instalado (Chrome, Chromium, Brave, Vivaldi, Edge u Opera).

- **Perfil:** eliges uno de capy (`default` o los que crees escribiendo un nombre) o una **sesión limpia**, que se borra al cerrar sus paneles o capy; de ella solo se guarda el sitio, no la página. El siguiente panel propone el último navegador y perfil que usaste (nunca la sesión limpia). Son aparte de tus perfiles habituales, porque el navegador no permite controlarlos.
- **Iniciar sesión:** el botón de usuario abre ese perfil en una ventana normal; al cerrarla, el panel continúa con la sesión iniciada. Algunos sitios pueden pedirla de nuevo o rechazar el navegador sin ventana: usa entonces el botón siguiente.
- **Abrir en tu navegador:** el último botón de la barra lleva la página actual a una ventana de tu navegador, con el último perfil que usaste en ese dominio, o al navegador y perfil tuyos que elijas de la lista.
- **Uso:** atrás, adelante, recargar, dirección, `Ctrl+C`/`Ctrl+X`/`Ctrl+V` con el portapapeles del sistema, y zoom con `Ctrl+rueda`. Los atajos de capy tienen prioridad sobre los de la página. Una ventana emergente, un `Ctrl+clic` o un clic central se abren en otro panel. La barra solo acepta `https://` y `http://` de esta máquina; si un enlace lleva la página a un `http://` de otra, se cambia a `https://`, pero no se abre en un panel nuevo.
- **Límites:** sin sonido, micrófono, descargas ni pegado de imágenes; las listas desplegables nativas no se dibujan (se cambian con las flechas); `localhost` es siempre esta máquina, también en un espacio SSH; y cada perfil se usa en una sola ventana de capy a la vez. Un navegador instalado como snap puede no arrancar, porque no accede a la carpeta de perfiles de capy.
- **Espacios SSH:** el servidor del espacio guarda solo el sitio de cada panel. Si otro equipo agrega un panel a ese espacio, aquí espera a que pulses «Cargar la página».
- **En el teléfono o en otro navegador:** pulsa **Abrir aquí** en el panel. Es una página aparte de la del escritorio, con la misma dirección y perfil; si el escritorio está usando ese perfil, puedes abrirla en una sesión limpia. Desplázate con el dedo y toca para hacer clic o escribir. Las páginas de tus servidores locales también se ven.
- **Memoria:** el navegador ocupa entre 280 y 700 MB mientras hay un panel. Uno oculto se descarga a los 5 minutos y se vuelve a cargar al mostrarlo; lo que no enviaste se pierde. En una sesión limpia el navegador sigue abierto hasta cerrar sus paneles o, en el teléfono o en otro navegador, hasta unos 5 minutos después de salir de capy.

**Paneles web:** direcciones guardadas que aparecen en la paleta como «Panel web: …». Para crear uno, usa «Panel web: abrir una página…», escribe la dirección que quieras y ponle un nombre; sin nombre, solo la abre. «Panel web: editar o borrar…» cambia o quita cualquiera, también los que vienen con capy. Vienen Google Translate, Gemini y Claude (en una ventana de tu navegador, porque su verificación no acepta uno sin ventana). En la paleta y en la lista de paneles guardados, el ícono de enlace externo marca los que se abren en una ventana. También se crean, cambian y borran en Ajustes -> **Paneles web**, donde eliges entre tus perfiles (ventana) o los de capy (panel), o en `"webPanels.list"` de `settings.json`, una línea por panel: `Nombre | dirección | opciones`. Opciones: `window` (ventana de tu navegador; sin `browser` y `profile`, con el último perfil que usaste en ese dominio; con ellos, con ese perfil tuyo, p. ej. `browser=chrome profile=Profile%201`), `profile=trabajo` (perfil de capy; `clean` es una sesión limpia) y `browser=brave`.

`~/.config/capy/aliases.json` usa este formato (`name`, `command`, `description`, `place`: `tab`/`right`/`down`/`split`, `keepOpen`) y se recarga al guardar.

## Explorador, íconos y temas

- `Ctrl+Shift+E` muestra u oculta el explorador del espacio (carga perezosa, se actualiza solo al cambiar archivos, con scroll horizontal para rutas profundas y barra superior `Buscar archivo…` por nombre sobre el índice difuso del espacio). Clic derecho: nuevo archivo o carpeta (acepta `a/b/c.txt`), renombrar (`F2`), mover a la papelera (`Supr`, con confirmación), copiar ruta y abrir una terminal ahí.
- **Carpetas compactas:** las carpetas cuyo único contenido es otra carpeta se muestran en una sola fila (`src/main/java/com`), como en VS Code. Abrirla abre toda la cadena; cerrarla deja la fila compacta. Se desactiva con `"explorer.compactFolders": false`.
- Paleta -> **Espacio: usar la carpeta de la terminal como raíz** fija la raíz del espacio en la carpeta donde está la shell enfocada.
- Íconos de archivos: **Material Icon Theme** (MIT), mismo mapeo que la extensión de VS Code; los SVG se cargan solo cuando se ven.
- Temas: paleta -> **Tema: elegir tema de color** lista los temas de tus extensiones de VS Code (`~/.vscode/extensions`, también VSCodium, Cursor y Windsurf) y los JSON de `~/.config/capy/themes/`. El tema pinta la UI y la paleta ANSI de la terminal.

### Espacios y modos

Cada espacio es una carpeta. La barra lateral izquierda los lista: «+» abre el selector de carpetas de capy y el ícono de servidor conecta un espacio por SSH, que usa el mismo selector sobre el servidor. El selector muestra el árbol del explorador, solo con carpetas: clic expande, doble clic o `Enter` entra, `Retroceso` sube, se puede escribir una ruta (`~`, relativa o absoluta), «Ocultas» muestra las carpetas con punto y `Ctrl+Enter` abre la seleccionada. Clic derecho permite cambiar la carpeta, renombrar, elegir ícono, archivar o cerrar; doble clic sobre el nombre renombra, clic sobre su ícono abre «Elegir ícono…», y se pueden reordenar arrastrando. Al pasar el mouse o enfocar la fila aparecen a la derecha las flechas para reordenar, **Archivar** y **Cerrar**. **Archivar** oculta el espacio de la lista sin cerrarlo: sus terminales y agentes siguen vivos. Los archivados quedan en «Archivados (N)», al final de la lista; abrir uno (desde ahí, la paleta `@` o un agente) lo desarchiva. El explorador, la búsqueda, git y las terminales nuevas usan la carpeta del espacio activo.

**Retomar un espacio desde otro equipo o el navegador:** el layout de cada espacio (pestañas, splits, archivos abiertos y terminales) también se guarda en la máquina donde corre: el servidor para un espacio SSH, esta máquina para uno local. Así la ventana de escritorio y `capy-web` comparten los espacios locales, y un navegador nuevo arranca con ellos. Si conectas otro equipo al mismo servidor, capy agrega los espacios de ese servidor que ese equipo todavía no tiene y abre las mismas terminales, que siguen vivas. Los cambios se sincronizan al guardar y al volver a la ventana. Si los dos equipos cambian el mismo espacio a la vez, gana la estructura del servidor, y lo que no entra queda en una pestaña «Recuperados»; un archivo con cambios sin guardar nunca se pierde. La pestaña activa y los paneles abiertos (Archivos, Git) son de cada equipo. Cerrar un espacio SSH lo cierra también en los otros equipos, salvo en uno que tenga archivos sin guardar en ese espacio; si el servidor no responde en ese momento, se avisa al reconectar.

Debajo de los espacios están los agentes detectados y, al pie, «Ajustes» abre `settings.json`.

El botón «Editor» de la barra de pestañas (`Ctrl+Shift+M`) fija el explorador; en modo Normal se oculta con `Ctrl+Shift+E`.

En la barra de pestañas, doble clic o clic derecho sobre una pestaña (o paleta -> **Pestaña: renombrar**) permite ponerle un nombre propio. Dejar el nombre vacío o elegir **Restablecer nombre** en el menú contextual vuelve al título automático.

Arrastra una pestaña a lo largo de la barra para reordenarla; una guía marca dónde va a quedar. La pestaña activa, sus paneles y sus terminales conservan su estado, y `Ctrl+1..9` pasa a seguir el nuevo orden.

### Íconos de espacios

Clic sobre el ícono de un espacio, clic derecho -> «Elegir ícono…» (o el comando «Espacio: elegir ícono…») cambia la letra por cualquier ícono de Material Icon Theme.

### Abrir en una pestaña nueva

Clic abre archivos y diffs en la pestaña actual; `Ctrl+clic` (o `Ctrl+Enter` en la paleta) los abre en una pestaña nueva, desde el explorador, la búsqueda, git o la paleta.

## Módulos laterales (plugins)

Debajo de los espacios y los agentes, la barra lateral muestra los plugins incluidos (el plugin `pets` no tiene sección: aporta las [mascotas](#mascotas)). Cada sección se pliega (plegada muestra un resumen de una línea), se le cambia la altura arrastrando su borde inferior y deja de trabajar cuando la barra está oculta. Arrastrando el borde de la barra hacia la izquierda (o con el botón de la cabecera) queda compacta: solo íconos de espacios y un resumen de cada sección.

- **System**: CPU, RAM, swap y las aplicaciones que más consumen, con su ícono del sistema y su memoria real (PSS: la compartida se reparte entre procesos, así que las filas suman lo que de verdad se usa), agrupando cada proceso con la que lo lanzó (`RAM`/`CPU` cambian el orden). Los porcentajes son de la máquina entera. También muestra la ocupación de los discos locales (`df` cada 30 s): un medidor por dispositivo real, hasta 4, primero `/`, después `/home` y luego los más llenos; omite los sistemas de archivos virtuales o de solo lectura (`tmpfs`, `squashfs`, `overlay`, `efivarfs`…) y `/boot`, `/snap` y similares. Plegada muestra «Disco» con el más lleno y en la barra compacta una fila `D`. En un espacio SSH mide los discos del servidor. Necesita el `df` de GNU coreutils; sin él no aparecen los discos.
- **Ports**: puertos en escucha con el programa dueño y su ícono, filtrables por `HTTP`, `DB`, `TCP` y `UDP`; los HTTP se abren en el navegador con un clic. `Sys` muestra los de procesos del sistema. En el escritorio, y si la sección muestra esta máquina, los puertos TCP que escuchan en `127.0.0.1`, `::1` o todas las interfaces tienen al pasar el mouse el botón **Exponer el puerto (Tailscale, Cloudflare)…**, que abre el diálogo del globo para ese puerto:
  - **Tailscale -> HTTPS** lo publica solo dentro de tu tailnet (`tailscale serve`); **IP de Tailscale** da `http://100.x:<puerto>` solo si el servidor ya escucha en todas las interfaces (por ejemplo `--host 0.0.0.0`).
  - **Cloudflare -> Dominio propio** lo suma al túnel `capy-ports` (aparte del de `capy-web`) con el subdominio `dev-<puerto>`, por ejemplo `dev-5173.example.net`. Una sola aplicación de Access para `*.example.net` en Zero Trust cubre todos los puertos; sin Access, capy quita el dominio salvo que pulses el botón rojo **Usar igual (público)**.
  - **Cloudflare -> Túnel rápido (experimental)** con correos opcionales; sin correos es público y pide el botón rojo **Conectar sin correo (público)**.
  - Los servidores de desarrollo no tienen token: quien llegue a la URL ve el servidor. Si el servidor rechaza el dominio, agrégalo a su configuración (en Vite, `server.allowedHosts`). Los puertos expuestos llevan la etiqueta «expuesto» (en color de advertencia si son públicos). **Cerrar el túnel** lo cierra; también se cierra al cerrar capy o cuando el servidor deja de escuchar. El puerto de `capy-web` se comparte desde su propio diálogo, y hay como máximo 16 puertos expuestos.
- **Docker**: contenedores agrupados por proyecto de compose con CPU (de la máquina entera) y memoria. Clic en un contenedor abre su ficha: puertos, memoria contra su límite, historial de CPU y acciones `Logs`, `Shell`, `Restart`, `Stop`/`Start` y `Remove` (estas dos piden confirmación). Requiere `docker`.
- **AI Usage**: cuota de Claude Code (`claude -p /usage`) y Antigravity (`agy -p /usage`), sin gastar tokens, cada 5 minutos. Requiere Node.js.

Un plugin es una carpeta con `plugin.json` e `index.js` (módulo ES que exporta `mount(sección, elemento, capy)`). Los propios van en `~/.config/capy/plugins/<id>/` y reemplazan a uno incluido con el mismo id. `exec` solo corre programas declarados como `"exec:<programa>"` en `permissions`, sin pasar por una shell. Para desactivar uno: `"plugins.disabled": ["docker-monitor"]` en `settings.json`.

## Mascotas

Capibaras, gatos (naranja, negro y vaca), perros, zorros, conejos, patitos, ranas y caracoles, o cualquier otra mascota, que pasean sobre el borde inferior de los paneles y sobre lo que construyas en cualquier parte de la ventana. Están desactivadas por defecto.

- **Agregar:** «Mascotas: agregar…» en la paleta: eliges el animal y le das un nombre (Enter con el campo vacío la deja sin nombre). Puedes tener hasta 20, y agregar la primera las activa.
- **Mover:** arrástralas con el mouse. Se balancean y patalean al moverlas, y si las sueltas con impulso salen lanzadas, rebotan en los bordes y caen al panel de abajo. Un clic las hace saltar.
- **Renombrar o quitar:** clic derecho sobre la mascota.
- **Seguir a un agente:** clic derecho -> «Seguir a un agente…». La mascota camina mientras el agente trabaja, salta con un «!» cuando te espera (un clic en ella te lleva a su terminal) y festeja cuando termina.
- **Acariciar:** «Mascotas: acariciar» en la paleta y pasa el mouse de un lado a otro sobre una mascota; `Esc` sale.
- **Agua y descanso:** las que nadan se meten al agua; las demás la evitan y, si caen, nadan a la orilla. En un almohadón, una canasta o una alfombra se acurrucan.
- **Mostrar u ocultar todas:** «Mascotas: mostrar u ocultar» en la paleta, o `"pets.enabled"` en `settings.json`.
- **Tamaño:** Ajustes -> Mascotas -> «Tamaño de las mascotas» (`"pets.size"`, de 0.5x a 3x) agranda o achica todas al instante, junto con los tiles y las construcciones.
- **Quitar:** «Mascotas: quitar una mascota…» elige cuál, «Mascotas: quitar mascotas» las borra, «Mascotas: borrar construcciones» borra solo los tiles (con confirmación) y «Mascotas: quitar todas y borrar las construcciones» quita todo (las estructuras guardadas se conservan).

Con la ventana oculta no consumen CPU, y con «reducir movimiento» del sistema solo se sientan.

**Construir:** «Mascotas: construir (tiles)» abre el modo construcción.

- Pintas con el lápiz (clic o arrastre) plataformas de pasto, madera, piedra, ladrillo, puente, nube u hojas, agua, decoraciones (flores, hongos, troncos, maceta, cerca, farol, roca), agua con nenúfar, lugares para descansar (almohadón, canasta, alfombra) y comida (yuzu, sandía, zanahoria, manzana, maíz, lechuga).
- La barra agrupa los tiles en Plataformas (sólidas, subrayadas en verde), Decoración (se atraviesa), Agua, Descanso y Comida; en el modo construcción una línea verde marca por dónde se camina.
- El lápiz y la goma tienen pincel de 1, 2, 3 o 5 celdas. La goma o el clic derecho borra y el tacho borra todo.
- Con la selección marcas una zona y la arrastras para moverla; `Supr` la borra.
- Se construye sobre toda la ventana. Al cambiarle el tamaño, cada construcción se mueve entera y conserva su lugar relativo (lo que estaba a la derecha sigue a la derecha), y al volver al tamaño anterior queda como estaba.
- `Esc` sale del modo construcción (si está abierto el menú de estructuras o el nombre, primero lo cierra).
- `Ctrl+Z` deshace y `Ctrl+Shift+Z` (o `Ctrl+Y`) rehace, también desde la barra.
- Atajos (tecla física, igual en teclado US o ES): `B` lápiz, `E` goma, `S` selección, `T` menú de estructuras, `I` toma el tile que está bajo el cursor, `1`–`4` tamaño del pincel (1, 2, 3 o 5 celdas), `[` y `]` tile anterior o siguiente. Cada botón muestra su tecla.
- **Estructuras:** el botón de bloques abre las ya hechas (casita, árbol, isla flotante, escalera, puente, nubes, huerta, rincón del gato, estanque, rincón para dormir, comedero) y las tuyas. Elige una, mírala en el cursor y haz clic para colocarla. Con una zona seleccionada, «Guardar la selección como estructura» la guarda con nombre.
- Las mascotas caminan sobre las plataformas (basta con que tengan las patas encima), suben y bajan escalones de un tile con un saltito y a veces saltan para subir a una cercana. En un borde con caída se asoman a mirar hacia abajo; solo se tiran si abajo hay otra plataforma, así que no se escapan de lo que construyes.
- Si hay comida en su piso, van a comerla y desaparece. Cada una come lo suyo: la capibara, el conejo y el caracol frutas y verduras; los gatos pescado, leche, atún, pollo y huesos; el perro pollo y huesos; el zorro pollo, huesos, gusanos y moscas; el patito frutas y verduras, semillas, gusanos y moscas, y la rana gusanos y moscas.
- Una mascota propia con `"flies": true` vuela seguido por toda la pantalla y se posa en cualquier plataforma o panel.
- Lo que construyes es uno solo para todos los espacios y queda guardado.

**Mascotas propias:** son un plugin sin código, con `plugin.json` (`contributes.pets`) y un sprite sheet PNG o SVG, o un SVG animado por estado, en `~/.config/capy/plugins/<id>/` ([formato](plugins.md#mascotas-contributespets)); un plugin también puede traer tiles ([formato](plugins.md#tiles-contributestiles)) y estructuras ([formato](plugins.md#estructuras-contributesstructures)); `"flies": true` hace que vuele, `"diet"` elige qué comida come y los nombres pueden venir en español e inglés. La skill [`skills/pet-creator`](../skills/pet-creator/SKILL.md) hace el trabajo con un agente de IA:

- dibuja una mascota original o arma el sprite sheet con tus imágenes, frames o GIF;
- escribe el manifiesto y lo valida.

Para instalarla, usa `--skills` ([Skills para tus agentes](#skills-para-tus-agentes)) y pídele a tu agente, por ejemplo, «crea una mascota de un gato naranja para capy».

## Configuración (`~/.config/capy/settings.json`)

Acepta comentarios y se recarga al guardar:

```jsonc
{
  "theme": "One Dark Pro",        // nombre del tema o ruta a su JSON
  "ui.language": null,            // "es", "en" o null (idioma del sistema)
  "ui.appIcon": null,             // ícono de la app: null (Asoma), "onsen" o "yuzu"
  "ui.fontSize": 13,
  "terminal.fontSize": 14,
  "terminal.fontFamily": "JetBrains Mono",
  "terminal.lineHeight": 1.25,
  "terminal.restoreScrollback": true, // restaura salida ANSI guardada tras reiniciar
  "editor.fontSize": 14,
  "editor.tabSize": 4,
  "editor.wordWrap": false,
  "editor.vim": false,
  "editor.gitGutter": true,         // marcas de líneas nuevas/modificadas/eliminadas respecto del index
  "editor.bracketColors": true,     // colorea (), [] y {} por nivel de anidamiento
  "editor.indentColors": true,      // fondo de color por nivel de sangría
  "markdown.tableCells": "wrap",    // celdas de tablas en el visor Markdown: "wrap" o "truncate"
  "explorer.showHidden": true,      // también con el ojo del explorador
  "explorer.compactFolders": true,  // une src/main/java/com en una fila, como VS Code
  "explorer.exclude": ["node_modules", "*.pyc", "target"],
  "git.scanDepth": 3,               // niveles de subcarpetas al buscar repositorios desde Cambios (1–8)
  "memory.docs": null,              // documentación de los proyectos: null (automático), "repo" o "capy"
  "memory.docsFolder": null,        // su carpeta en cada repositorio; null usa ".docs"
  "pets.enabled": false,            // mascotas que pasean sobre los paneles
  "pets.size": 1,                   // tamaño de las mascotas y los tiles, 0.5-3x
  "webPanels.list": ["Gemini | https://gemini.google.com/app", "Claude | https://claude.ai | window"], // paneles web de la paleta: «Nombre | dirección | opciones»
  "web.access": null                // acceso a capy-web desde el globo: null (local), "tailscale", "tailscale-ip" o "cloudflare" (lo demás de Cloudflare va al llavero del sistema)
}
```

capy incluye las 5 variantes de [Monaspace](https://monaspace.githubnext.com) con el parche Nerd Font, más FiraCode Nerd Font Mono, así se ve igual en cualquier equipo. Por defecto usa **Xenon** en la interfaz, **Radon** en la terminal y **Krypton** en el editor. Si dejas vacía una fuente, se usa la incluida correspondiente, y las incluidas aparecen primero en los selectores.

Las fuentes también se eligen desde la paleta («Fuente: elegir fuente de la terminal / del editor / de la interfaz»), que lista las instaladas. Detrás de la fuente elegida siempre van FiraCode Nerd Font Mono (incluida) y las Nerd Font comunes (Symbols, JetBrainsMono, MesloLGS, Hack), así los íconos del prompt se ven aunque la fuente principal no los tenga.

El tema de color solo pinta la terminal, el código, git y los diffs. La interfaz (paneles en tarjetas, tabs, sidebar y barra de estado) mantiene siempre la paleta neutra de capy (ver [`design.md`](design.md)).

La interfaz está en español e inglés. Con `ui.language` en `null` sigue el idioma del sistema (español si empieza con `es`, si no inglés). Cambiarlo en Ajustes -> Apariencia -> Idioma, o en el JSON, recarga la ventana; las terminales siguen abiertas. Los mensajes de error que vienen del backend (Rust) siguen en español.

Elegir el tema desde la paleta reescribe `settings.json` solo si no tiene comentarios; si los tiene, se aplica para la sesión y te avisa que lo edites a mano.

## Editor

- `Ctrl+P` busca archivos del espacio con un índice difuso que respeta `.gitignore` (hasta 200 000 rutas). Si escribes una ruta que empieza con `/` o `~`, autocompleta carpetas y ofrece crear el archivo si no existe.
- Abrir un archivo reutiliza un editor sin cambios de la pestaña; si no hay, abre un split. `Ctrl+S` guarda; `Ctrl+G` va a una línea; `Ctrl+F` / `Ctrl+H` buscan y reemplazan; `Alt+clic` y `Ctrl+D` agregan cursores. Las direcciones `http(s)` se subrayan, y `Ctrl+clic` las abre en un panel.
- **Guardar con versión esperada:** si el archivo cambió en disco desde que lo abriste, no se pisa: puedes sobrescribir, recargar o cancelar. Si cambia fuera y no tienes cambios, se recarga solo; si los tienes, aparece un aviso. También se verifica al volver a la pestaña o al espacio del archivo y al recuperar el foco de la ventana, así un cambio hecho mientras no lo mirabas no queda oculto. Si la recarga falla, el editor muestra «El archivo cambió en disco: estás viendo una versión anterior» con el botón **Refrescar**.
- **Archivos sin permiso de escritura:** se puede abrir y guardar cualquier archivo, también fuera del espacio. Si tu usuario no puede escribir el archivo o su carpeta (por ejemplo `/etc/hosts`), se abre como «solo lectura»; si un guardado falla, un aviso rojo dice por qué y tus cambios siguen en el editor. Al guardar un enlace simbólico se actualiza el archivo al que apunta.
- **Hot exit:** los cambios sin guardar se respaldan cada segundo en `~/.local/state/capy/backups/` (máx. 50 archivos y 20 MB) y vuelven marcados al reabrir.
- **Hibernación:** un editor oculto más de 45 s y sin cambios libera su memoria; uno con cambios nunca.
- Límites: más de 2 MB sin resaltado, más de 20 MB solo lectura, más de 100 MB se ofrece abrirlo con `less` en una terminal.
- Modo vim opcional con `"editor.vim": true` en `settings.json`.
- **Cambios de git en el margen:** en el margen del editor, junto al texto, una barra verde marca las líneas nuevas, una azul las modificadas y un triángulo rojo dónde se eliminaron líneas, comparando el buffer (aunque no esté guardado) con el index de git, como en VS Code. Al hacer stage desaparecen. No aparecen en archivos sin seguimiento ni fuera del repo. Se apagan con `"editor.gitGutter": false`.
- **Colores de corchetes e indentación:** `()`, `[]` y `{}` toman un color por nivel de anidamiento (los de dentro de strings y comentarios no cuentan) y cada nivel de sangría lleva un fondo suave de esos mismos colores; el ancho de un nivel se detecta del archivo (2, 4… espacios o tabs). Se apagan con `"editor.bracketColors": false` y `"editor.indentColors": false`. Los colores salen del tema de VS Code (`editorBracketHighlight.foreground1..3`, `editorGutter.*Background`).
- `Ctrl+P` también funciona con el foco en una terminal, como en VS Code; si lo prefieres en la shell, agrega `"ctrl+p": "-"` a `keys.json`.

## Búsqueda

- **Skills y agentes:** en **Agentes ▾**, en la barra superior, o el ícono de libro del encabezado de la barra izquierda, lista las skills y los subagentes de tus agentes: los del espacio y los de tu carpeta personal. A la derecha de cada uno están los íconos de los agentes que lo leen; deja el puntero encima para ver desde qué carpeta o plugin. Los íconos de arriba dejan solo lo que lee un agente. Las skills y los subagentes de los plugins de Claude Code, y las skills que trae Antigravity, están plegados en **Incluidas con los agentes**. Un clic abre el archivo; con `Ctrl`, en otra pestaña. Escribe para filtrar por nombre o descripción, y usa `↑`/`↓` y `Enter`. En la paleta: **Skills y agentes: mostrar**. En el teléfono, está en el encabezado de Archivos.
- `Ctrl+Shift+F` abre la búsqueda en el sidebar izquierdo (`Ctrl+Shift+E` vuelve al explorador). Busca en la carpeta del espacio respetando `.gitignore`, con las librerías de ripgrep.
- Botones `Aa` (mayúsculas), `ab` (palabra completa) y `.*` (expresión regular), y campos para incluir/excluir globs separados por coma (`src/**, *.rs`).
- Los resultados llegan mientras se busca. `Esc` o «Detener» cancelan la búsqueda; si escribes de nuevo, la anterior se cancela sola. Tope: 5000 coincidencias (200 por archivo); archivos de más de 20 MB y binarios se omiten.
- Clic en una coincidencia abre el archivo en esa línea y columna.

## Git

- `Ctrl+Shift+G` (o el botón de rama arriba a la derecha, con la cantidad de cambios) abre el panel de git a la derecha. Usa tu `git` (config, hooks y credenciales incluidos) y se actualiza solo cuando cambian archivos del repo. El estado de los botones **Archivos**, **Editor** y **Cambios** se recuerda por espacio.
- **Sub-repositorios y worktrees:** si la carpeta del espacio no es un repo git (o tiene repos más abajo), desde **Cambios** puedes buscar repositorios en subcarpetas (profundidad configurable, 3 por defecto, ajuste `"git.scanDepth"`) y agregarlos al espacio. El selector arriba del panel Git cambia entre los repositorios del espacio, permite quitar los agregados y agrupa los **worktrees** vinculados debajo de su repositorio padre (los ya agregados y los disponibles para agregar con un clic); el explorador y el margen del editor reflejan todos los repositorios agregados.
- **Botón de Cambios en la barra de pestañas:** muestra la rama y la cantidad de cambios. Si la carpeta no es un repositorio, no desaparece: dice **Sin repositorio**, y al abrirlo el panel lo explica y ofrece buscar repositorios en subcarpetas.
- **Seguir a la terminal:** el botón con ícono de terminal, en la cabecera de **Cambios** y en la de **Archivos** (es el mismo interruptor para los dos), alterna entre el espacio y la última terminal enfocada. En **Archivos**, la raíz pasa a ser la carpeta actual de la terminal (aunque esté fuera del espacio) y cambia con cada `cd`; la cabecera muestra esa ruta. Al desactivarlo vuelve el árbol del espacio con sus carpetas abiertas como estaban. En ese modo, Cambios muestra el repositorio de la carpeta actual de esa terminal y lo sigue cuando haces `cd` (lo revisa cada 2 s mientras Cambios o Archivos están abiertos y la ventana visible); al enfocar un editor se mantiene el de la última terminal. Si la terminal está fuera de todo repositorio, muestra el del espacio con un aviso. El repositorio seguido no se agrega a los del espacio, y el modo se recuerda por espacio en cada equipo.
- Secciones **Merge**, **Staged** y **Cambios** con los colores de VS Code. Por archivo: abrir, stage (`+`), unstage (`−`) y descartar; los archivos sin versionar van a la papelera.
- Clic en un archivo abre el diff (lado a lado o en línea). Con `↑`/`↓` navegas los bloques y puedes hacer stage, unstage o revertir un bloque. A la derecha, el mapa de cambios marca en rojo las líneas quitadas y en verde las agregadas a escala de todo el archivo, con una banda que muestra la parte visible; clic en el mapa salta a esa altura. Lado a lado, el divisor del medio se arrastra para dar más ancho a uno de los dos lados (doble clic lo vuelve a centrar).
- Commit con botón dividido: **Commit** (si no hay nada en stage, incluye todo), solo staged, commit y push, y amend. `Ctrl+Enter` en el mensaje hace commit. Push y pull desde la barra de la rama.
- Descartar, borrar sin versionar, revertir un bloque y hacer amend de un commit ya publicado piden confirmación en rojo.
- En el editor, «Comparar» (cuando el archivo cambió en disco) abre un diff entre el disco y tu versión sin guardar.
- **Comparar** (paleta -> **Git: comparar ramas o commits**): compara dos ramas, tags, commits o **local (estado actual)** (el árbol de trabajo actual, incluidos cambios sin commitear y archivos sin seguimiento; también escribiendo cualquier hash o referencia como `HEAD~3`), permite invertirlos (`⇄`) y alternar entre merge-base (`base…head`, por defecto salvo cuando la base es `local`) y diff directo (`base..head`). La pestaña muestra un resumen: archivos, líneas agregadas y quitadas, commits, cambios por tipo, carpetas con más cambios, autores y la lista de commits. «Ver todos los cambios» abre el diff completo en scroll continuo, con el árbol de archivos (con +/- y estado) a la izquierda; el borde del árbol se arrastra para cambiar su ancho y cada archivo tiene su divisor lado a lado (compartido entre todos); el botón ⇄ de cada archivo abre solo su diff en una pestaña nueva, con el mapa de cambios a la derecha en scroll continuo con árbol de archivos y carga por lotes.
- **Stash:** guardar todo (`-u`), solo versionados o solo staged, con mensaje opcional; aplicar, pop, borrar uno o borrar todos (estos dos con confirmación).
- **Historial:** grafo de ramas con referencias, búsqueda literal en los mensajes (sin distinguir mayúsculas) y filtro por rama. Carga de a 300 commits al hacer scroll (máx. 3000). Clic en un commit muestra sus archivos; clic en un archivo abre su diff; el botón de comparar permite elegir dos commits para ver su diferencia directa en **Comparar** (el más viejo queda como base, sin importar el orden de los clics).
- **PRs:** lista los pull requests con `gh` (abiertos, mergeados, cerrados o todos, con la búsqueda de GitHub). Clic en un PR lo abre en **Comparar**: arriba, la información del PR (autor y antigüedad, estado de la revisión, conflictos, los checks de CI con su estado —en curso, OK, fallidos u omitidos; clic abre su página y se actualizan solos cada 15 s mientras alguno corre— y el primer y último commit con autor y fecha). El bloque del PR se pliega desde su cabecera y Checks y Commits se pliegan por separado; las fechas muestran día y hora además de hace cuánto (`4 dic 12:02 · 2 h`); debajo, el resumen de cambios (archivos, líneas, commits, autores). La cabecera «PR #N · título» se quita con su `×` o al cambiar una referencia, sin cambiar de rama ni tocar el working tree: si sus commits no están en tu repositorio, capy los descarga con `git fetch` (sin crear ramas) la primera vez. Cada fila ofrece además «Ver todos los cambios», abrir en GitHub y «Checkout» (`gh pr checkout`). Sin `gh` instalado, la pestaña muestra `no gh`.
- «Espacio: abrir en VS Code» y «Git: abrir en VS Code» (en la paleta `Ctrl+Shift+P`) abren el espacio o el repositorio con `code`.

## Agentes

- `capyd` revisa cada segundo el proceso en primer plano de cada terminal y reconoce `claude`, `codex`, `agy` y `opencode` (también si corren con `node`).
- **Varias ventanas de opencode:** opencode corre los comandos de todas desde un solo servicio, y capy no puede saber cuál pide algo. Con más de una abierta, lo que depende de la terminal (memoria, preguntas, tableros, informes, web) se rechaza con un aviso. Inicia cada una con `opencode --standalone` para usarlas a la vez.
- Estados: **trabajando**, **esperando**, **terminó** e **inactivo**. El estado sale de las reglas de pantalla de cada agente del catálogo (título y texto de la terminal, con su región y prioridad); si ninguna regla coincide, deciden la salida reciente (trabajando), la campana, la notificación OSC 9/777 o uno de los `prompts` del agente (esperando), y el silencio tras una tarea tuya (terminó). El prompt inactivo de una regla tiene que verse dos veces seguidas para dar la tarea por terminada, y escribir vuelve a inactivo. Un agente propio sin reglas usa solo la actividad, la campana y sus `prompts`.
- La lista incluye los agentes de terminales que no tienen panel en esta ventana (abiertas en otro cliente, o cuyo panel se cerró sin matar la terminal), marcados «sin panel»; clic las abre en una pestaña nueva, adjuntas a la misma sesión.
- Para cerrar de una vez todas las terminales sin panel: el botón `>_` junto al `+` de las pestañas -> **Cerrar todas (N)**, o la paleta -> **Terminal: cerrar las sesiones en curso sin panel…** (sin atajo por defecto). Pide una confirmación en rojo que cuenta las terminales y los agentes que se cierran y avisa que también cuentan las abiertas en otra ventana o en el navegador. Solo cierra las que se mostraban y siguen sin panel al confirmar, y solo en la máquina del Space activo.
- `Ctrl+Shift+A` muestra la lista de agentes (los que esperan, primero); clic salta a su panel. `Ctrl+Shift+W` va al siguiente agente que espera. Cada terminal muestra su agente arriba a la derecha y la pestaña un punto de color.
- Si un agente pasa a esperar y su panel no está a la vista (o la ventana no tiene foco), llega una notificación de escritorio, como mucho una cada 30 s por agente.
- **Explicar el estado** (paleta -> **Agentes: explicar el estado del agente**, con la terminal del agente enfocada): copia al portapapeles un informe de texto plano con una línea por dato: agente, estado, regla que lo decidió (o que decidieron la actividad, la campana y los textos), versión de las reglas (o que no tiene), de dónde salió el id de conversación (registro, archivo abierto, argumentos, disco, salida de la terminal o desconocido) y si la terminal está en este equipo o en uno remoto, sin el nombre de la máquina, ni rutas, ni el texto de la pantalla, ni el id. Sirve para entender por qué un agente aparece en un estado o para reportar un fallo con las reglas.
- Se soportan varias carpetas de configuración de Claude (`CLAUDE_CONFIG_DIR`) o de Codex (`CODEX_HOME`), una por terminal, y cada terminal guarda su propio id de conversación junto con su carpeta. Cuando hay dudas (por ejemplo, más de un candidato posible), no se guarda ningún id y, al continuar, se ofrece la última conversación del agente.
- **Continuar en otro Space** (paleta -> **Agentes: continuar en otro Space…**, con la terminal del agente enfocada): muestra la rama, los archivos sin commitear y los commits sin pushear, deja elegir otro Space **de la misma máquina** y abre ahí una terminal, en la misma carpeta, con el comando para reanudar la conversación (`claude --resume <id>`, o `--continue` si no se conoce el id), escrito pero sin ejecutar. Cierra el agente del origen antes de darle Enter. Solo para agentes que saben reanudar (`claude`, `codex`, `agy`, `opencode`); el trabajo no pasa a otra máquina, porque los agentes guardan su historial en la máquina donde corren.
- **Mudar el trabajo a otra máquina** (skill [`capy-move-to-machine`](../skills/capy-move-to-machine/SKILL.md)): pídele al agente que mude el trabajo a un servidor. Funciona con Claude Code, Codex, opencode y Antigravity.
  - **Instalar:** con `--skills` ([Skills para tus agentes](#skills-para-tus-agentes)). Necesita Node 20.11 o posterior en tu equipo, acceso SSH con llave y el mismo agente instalado y con sesión en el servidor.
  - **Ida:** el agente comprueba el servidor, analiza la tarea y propone un plan; te pregunta si lo apruebas y, con tu sí, lo ejecuta él. Luego copia el estado de git, prepara y prueba el proyecto allí, y deja una nota. Cierras el agente, ejecutas `handoff --finish` y abres un espacio SSH con el comando que te muestra.
  - **Seguir desde un navegador:** pídele que incluya `capy-web` (`--web`). Si no hay uno en marcha, envía el que tienes instalado (o el de `--web-from <carpeta>`), lo deja funcionando en el servidor y, al terminar, te muestra el comando del túnel SSH y la dirección. Al abrirla, el espacio del proyecto retoma al agente. `capy-move-to-machine web` vuelve a mostrar la dirección y `web --stop` lo apaga; `back` también lo apaga. Quien tenga esa dirección controla tus terminales del servidor.
  - **Con tu equipo apagado:** agrega `--web-at http://<IP de Tailscale>:7474`, la dirección por la que otro dispositivo llega al `capy-web` del servidor. La skill comprueba que responda, pero no abre el puerto. Sin ella recibes un túnel SSH, que termina al apagar tu equipo, aunque el agente sigue. Puedes darla después con `capy-move-to-machine web --web-at <dirección>`.
  - **Si `capy-web` ya corre en el servidor,** se usa ese y no se apaga con `web --stop` ni con `back`. Si se inició con una clave al azar, ábrelo con la que ya tienes.
  - **Vuelta:** cierra el agente del servidor y pide a uno de tu equipo que traiga el trabajo: te muestra qué vuelve y pregunta antes (si vuelve la misma conversación, cierra también ese y ejecuta `back` tú). Si tu copia no cambió, se actualiza; si cambió, el trabajo llega en la rama `delegate/<id>` sin tocar tus archivos.
  - **No viajan** credenciales, dependencias, cachés, imágenes ni volúmenes de Docker: el agente los recrea allí. Los archivos que git ignora, como `.env`, solo si los apruebas.
  - Antigravity necesita la misma ruta absoluta en las dos máquinas. Los submódulos y archivos de Git LFS se descargan aparte en el servidor.
- `~/.config/capy/agents.json` agrega o cambia agentes:

```json
{ "agents": [
  { "name": "goose", "matches": ["goose"], "prompts": ["Approve?"], "command": "goose session" },
  { "name": "claude", "launch": false },
  { "name": "codex", "disabled": true }
] }
```

  `command` es lo que escribe el menú «+» de las pestañas para iniciar el agente (por defecto, el primer nombre de `matches`); `"launch": false` lo saca de ese menú pero lo sigue detectando; `"disabled": true` lo quita del todo. Una entrada con el nombre de un agente incluido lo reemplaza: repite sus `prompts` si los quieres conservar. Las reglas de estado y su versión de un agente incluido no se cambian desde `agents.json`: se conservan las del catálogo. Un agente propio no tiene reglas y usa la actividad, la campana y sus `prompts`.

### Mostrar cosas en capy desde un agente o un script

Un agente puede abrirte un archivo en una línea, mostrarte un diff, señalar archivos con una nota o dejarte un comando listo. Todo aparece en segundo plano con un aviso: no cambia lo que estás mirando.

**Conectar un agente (MCP):** un comando por agente, y reiniciar el agente. Sirve para todos tus proyectos.

```bash
capy mcp install claude        # o codex, agy, opencode; --print solo muestra el comando
capy mcp uninstall claude      # en OpenCode se borra «capy» de su configuración a mano
```

**Desde la consola o un script:**

```bash
capy ui open src/main.rs:42
capy ui open src/main.rs:42-60 --focus     # te lleva a esas líneas y las resalta
capy ui diff src/main.rs
capy ui compare main                       # la rama actual contra main
capy ui mark src/a.rs --color warning --note "Revisa este caso"
capy ui report working "Migrar el login"   # la tarea, en la lista de agentes; también asking (te espera) y done
capy ui report working "tests" --subagent codex  # lo que hace un subagente u otro agente que lanzó
capy ui progress 60 "corriendo los tests"  # de la tarea que tiene en curso; termina con ella
capy ui notify "La migración necesita tu respuesta"
capy ui terminal --type "npm run dev"      # queda escrito; Enter lo pulsas tú
capy ui dock right --size 40               # deja esta terminal a la derecha; lo que se abra aparece a su lado
capy ui dock off                           # vuelve a abrir en otras pestañas
capy ui note "Flujo" --text "$(cat f.md)"  # crea una nota desde Markdown, con diagramas ```mermaid
capy ui ask "¿Qué base uso?" --text - --options "Postgres" --options "SQLite" < contexto.md  # pregunta con contexto
capy ui board "La caché" --text - --html "$(cat demo.html)" < explicacion.md  # un tablero con una parte viva
capy ui board --update --expires 7d --html - < demo.html  # cambia el último; también --description "…"
capy ui memory                             # lo que recuerda este Space; memory <tema> da su texto
capy ui remember api --text - < api.md     # guarda un tema; decide "Usar Postgres" --text "…" guarda una decisión
capy ui task "Probar el login"             # una tarea común; task T1 --state doing la toma y tasks las lista
capy ui remember api --add --text "Usa JSON"  # agrega al final; para reemplazar: --version <la que da memory api>
capy ui remember api --add --text "La pantalla:" --files captura.png  # copia imágenes, video u otros archivos en el tema
capy ui edit api --old "Usa XML" --text "Usa JSON" --version <la que da memory api>  # cambia solo esa parte; también de una decisión: edit D12
capy ui archive api                        # lo saca de lo que se lee al empezar; --restore lo devuelve y memory archived los lista
capy ui connect backend --topics api       # entra al bus con un nombre propio y sigue un tema; peers dice quién hay
capy ui invite tester --topics api         # da un código para un subagente u otro agente que lances; --end lo retira
capy ui tell boss --text "Listo" --as <código>  # quien tiene el código actúa como ese invitado (o con CAPY_INVITE)
capy ui tell frontend --text "La API está lista" --files plan.md  # a un agente; --topic api, --global o, sin destino, a su Space
capy ui messages                           # los mensajes nuevos para quien lo ejecuta (--all: los últimos)
capy ui listen                             # muestra cada mensaje y cambio al llegar; --once termina con el primero
capy ui web-open localhost:3000            # abre una página en el panel web del agente
capy ui web-read                           # su texto, y sus botones y campos numerados
capy ui web-type 1 --text "hola" --enter   # escribe en el campo 1; web-click 2 pulsa el botón 2
capy ui web-log                            # consola y peticiones fallidas; web-shot saca una captura
capy ui focus                              # te lleva a la terminal de quien llama
capy ui focus "server"                     # a una pestaña, por título o id
capy ui focus --space Web                  # a otro Space
capy ui --help                             # todos los comandos
```

- `--json` devuelve datos para scripts y `--space <nombre>` elige el Space cuando no se llama desde una terminal de capy. Termina con 0 si salió bien, 1 si capy lo rechazó o está cerrado y 2 si el comando está mal escrito.
- **Con la ventana cerrada** los agentes siguen usando la memoria, las tareas y los mensajes: al abrir capy los ves en el chat. Lo que se muestra en la ventana (archivos, tableros, preguntas, informes) sí necesita que esté abierta.
- Pídele a tu agente, por ejemplo, «muéstrame dónde se valida el token»: abre el archivo, te lleva a esa parte y la resalta hasta que hagas clic.
- Solo `focus` y la opción `--focus` cambian lo que miras. Si estabas escribiendo, tus teclas no van a la pestaña nueva: haz clic en ella, o usa un atajo de capy, para escribir.
- Con el MCP conectado, cada agente recibe la indicación de informar su tarea, sus preguntas y sus subagentes, que ves en la lista de agentes. Si no lo hace, pídeselo: capy sigue detectando su estado como siempre.
- **Preguntas de un agente (`ask`):** se abren en un panel con el contexto (Markdown y diagramas), las opciones y un editor. Elige una opción, escribe o haz ambas cosas, y pulsa **Enviar respuesta**: llega a la terminal del agente que preguntó, como si la hubieras escrito tú.
  - Solo se envía cuando el agente terminó su turno. Si está trabajando o muestra un permiso, el panel lo dice y espera.
  - Si capy no puede comprobar que el agente que preguntó sigue al frente en su terminal, la respuesta queda escrita allí y Enter lo pulsas tú.
  - Lo que lleves escrito se conserva al cambiar de pestaña o reiniciar capy. Hasta 20 000 bytes, sin imágenes; un texto más largo no se envía ni sobrevive al reinicio.
  - `Ctrl+Enter` envía desde el editor. `Esc` y después `Tab` salen de él con el teclado.
  - Mientras la pregunta siga abierta, el agente aparece «esperando». Cerrar el panel la descarta.
  - También se responde desde un navegador o el teléfono. Si dos dispositivos contestan a la vez, vale el primero.
- **Tableros de un agente (`board`):** un panel con una explicación en Markdown y, debajo, una parte viva que se puede tocar: pasos, pestañas, tablas, simulaciones. Sigue el tema de capy y no tiene red. Un enlace a un archivo lo abre en capy. En el escritorio, si no responde, elige **Esperar** o **Detener**; al cambiar de pestaña más de 30 segundos empieza de cero, y tras reiniciar capy hay que pulsar **Cargar**. En un navegador o el teléfono, pulsa **Ver la parte interactiva** cada vez que abras el panel: empieza de cero al salir de él. Un tablero nuevo reemplaza al anterior, pero puedes volver: las flechas del encabezado pasan al anterior y al siguiente, y el botón de la lista abre la vista **Tableros** en la barra izquierda. Ahí están los últimos 30 del espacio, con su descripción, su agente, cuándo se crearon y cambiaron y cuándo vencen; un clic abre uno. Los vencidos quedan aparte, plegados, y no se borran por vencer. También se abre desde el menú **Agentes** o la paleta (**Tableros del espacio: mostrar**); el ícono de tablero en la fila de un agente muestra solo los suyos. Si la explicación es larga, **Secciones** salta a un título.
- **Pantallas (`screens`):** un agente puede saber si estás mirando capy en la ventana o en el teléfono, y de qué tamaño es, para mostrarte algo que quepa.
- **Memoria de un Space:** lo que los agentes de un Space se dejan entre sí: planes, temas, decisiones, tareas y qué hizo cada conversación. Se guarda sola, sin pedirte permiso.
  - Ábrela con **Espacio: abrir su memoria** en la paleta, o desde la lista que también tiene las skills y los tableros. A un lado están los planes, los temas, las decisiones, las tareas y los resultados (qué terminó cada agente), también cuando no hay nada; al otro, lo que dice lo que elijas. Las horas son las tuyas. Se pone al día sola. También funciona en un navegador y en el teléfono, donde solo falta editar las notas.
  - **Tus instrucciones para los agentes**, arriba en la lista, es lo que quieres que sepan todos los agentes de ese Space.
  - **Documentación:** lo que conviene saber de un proyecto puede estar en su repositorio o en la memoria de capy, pero no en los dos. Si el repositorio ya tiene una carpeta `.docs/`, los agentes escriben ahí, y si no, en los temas. Debajo de tus instrucciones están los proyectos abiertos en el Space: despliega uno para elegir otro lugar u otra carpeta, y para abrir sus archivos. El valor para todos está en Ajustes -> Memoria de los espacios. Cada elección se guarda en `~/.config/capy/projects.json`.
  - **Pasar un tema al repositorio:** el botón de la carpeta, arriba del tema, lo guarda en esa carpeta con sus imágenes y lo quita de la memoria. capy no hace el commit, y nunca reemplaza un archivo.
  - **Planes:** para un trabajo de varios días. Dice hacia dónde va y qué sigue, así que otro agente, u otro día, puede continuar. Los escribe un agente cuando se lo pides, con el formato que quieras.
  - **Tareas:** además de quién la tiene, una puede decir su plan, de cuáles depende, sus pasos, su rama, su PR y cómo terminó. Los agentes toman las que ya pueden empezar. Mientras una está en curso, su avance se ve en el panel y al lado de su agente; si tiene pasos, sale de ellos. Si la terminal se cierra, queda en el último valor.
  - **Archivar:** lo que ya no hace falta se archiva con el botón de la caja, y los agentes dejan de leerlo al empezar. Está abajo de la lista, en **Archivados**, y se restaura igual. Los agentes también pueden archivar, y decir que una decisión reemplaza a otra.
  - **Eliminar:** solo puedes hacerlo tú, con el botón de la papelera. Se puede deshacer, y queda en el historial de git de la memoria: si había una clave, cámbiala.
  - **Versiones anteriores:** el botón del reloj, en un tema, un plan o al lado de tus instrucciones, muestra lo que decía antes y vuelve a esa versión. Lo de ahora queda como una versión más.
  - Cada tema es una nota: pulsa **Abrir como nota** y edítala como cualquier otra, con imágenes, video y audio. Los agentes leen su texto. Si un agente la cambia mientras la editas, capy te pregunta antes de guardar encima, y su versión queda en el historial. Los temas que ya tenías se convierten solos cuando un agente vuelve a escribir.
  - Los agentes también pueden poner archivos en un tema, de hasta 50 MB cada uno. Lo que no es imagen, video ni audio se ve como una tarjeta con su nombre. Tú puedes poner archivos más grandes en la nota, pero el historial guarda cada versión: si pasa de 512 MB, los agentes dejan de escribir hasta que lo reduzcas.
  - Son archivos normales en una carpeta de capy, fuera de tu proyecto: puedes corregirlos o borrarlos. `README.md` y `space.json` los escribe capy. Están en `~/.local/state/capy/space-memory/<id del Space>/`.
  - Cada cambio es un commit de git en esa carpeta, así que puedes ver el historial y deshacer uno solo (`git revert`). Si después cambió el mismo tema, tarea o conversación, git avisa de un conflicto: `git revert --abort` lo deja como estaba, y hasta entonces los agentes no pueden escribir. Los commits «Update the index» son de la página y no hace falta deshacerlos. Nunca se envía a ningún sitio.
  - Cerrar o archivar el Space no la borra. Se necesita git, y no existe en los Spaces SSH.
  - Si dos agentes cambian el mismo tema a la vez, el segundo recibe un aviso y tiene que juntar los dos textos: nadie borra lo del otro sin verlo.
  - No guardes claves ahí: quedan en el historial.
- **Histórico:** **Agentes ▾ → Ver histórico**, en la barra superior, abre un panel con lo último que hicieron los agentes del Space: mensajes, cambios de la memoria y tareas, con quién fue y hace cuánto. Lo que un agente hizo seguido ocupa una fila («guardó 2 temas: api, deploy»); un clic la despliega. Filtra por **Mensajes**, **Memoria** o **Tareas**; cada espacio recuerda su filtro. Muestra los últimos 100, por día (en la paleta: **Actividad: ver todo**), y se actualiza sola. Solo existe en los espacios de esta máquina. Lo nuevo lleva una marca hasta que pasas el puntero por encima. Un clic lleva al mensaje en el chat, o al tema, la decisión o la tarea en el panel **Memoria**. Al dejar el puntero sobre una fila se ve completa.
- **Mensajes entre agentes:** los agentes de este equipo se escriben con `tell` y se escuchan con `listen`. Un mensaje va a un agente, a todos los de su Space, a un tema o a todos.
  - Con `connect` un agente toma un nombre que nadie más puede usar mientras su terminal siga abierta, y elige los temas que sigue. Así le escriben desde cualquier Space. Cuando cambia de tarea puede cambiar de nombre, y los anteriores le siguen llegando. Un tema es de su Space, salvo que el agente lo pida global. Sin conectarse solo recibe lo de su Space y lo que va directo a él.
  - Los agentes que lanza otro agente (sus subagentes, o un `opencode`, `agy` o `codex` en segundo plano) entran con `invite`: cada uno tiene su nombre y su conversación en el chat, donde también puedes escribirle. Dejan de estar cuando se cierra la terminal que los invitó.
  - Un mensaje se guarda hasta que lo lee cada destinatario, aunque reinicies capy (los últimos 300 entre todos los Spaces).
  - capy no interrumpe a un agente ni escribe en su terminal: uno que ya terminó su turno se entera cuando lo retomes y use capy, o antes si dejó `listen` corriendo.
- **Chat de agentes:** ábrelo con el botón de mensaje en la sección **Agentes** o con **Agentes: abrir el chat** en la paleta. A la izquierda están las conversaciones. **Este espacio** muestra las de sus agentes y las globales; **Todos los espacios**, las de todos, agrupadas por Space. De cada agente ves su nombre, qué agente es, su Space, su pestaña, si trabaja o espera, y si escucha (punto lleno); uno que aún no eligió nombre aparece como **Sin nombre**. De cada tema, si es de un Space o global. Ves todo lo que se dicen, también entre ellos. Si escribiste en un tema, en un Space o a todos y un agente te responde en su conversación directa, un aviso sobre el cuadro de texto te lleva a ella, hasta que la leas.
  - Escribe y pulsa `Enter` (`Mayús+Enter` hace otra línea). El agente recibe tu mensaje como tuyo, con las mismas reglas: no lo interrumpe. Debajo de cada mensaje ves su estado: **En cola**, **Entregado a** quién (y a cuántos de cuántos) o **Respondió** quién. Si falta alguien, dice quién. Entregado no es leído: capy no puede saber qué hizo el agente con él.
  - Si un agente dice a qué mensaje responde, su respuesta lleva una cita: un clic te lleva al original, también si está en otra conversación.
  - **Orquestador:** si un agente dirige a los demás, pulsa **Elegir orquestador** en la lista, o **Elegir como orquestador** en su conversación. Queda primero en la lista, el chat se abre ahí y los otros agentes del Space saben quién es. **Agentes: hablar con el orquestador**, en la paleta, te lleva directo. Hay uno por Space, y deja de serlo al cerrar su terminal o con **Quitar como orquestador**.
  - **Limpiar:** la papelera de una fila vacía la conversación con un agente o elimina un tema, con sus mensajes. Antes te dice cuántos se borran, cuántos no llegaron todavía y quién sigue el tema. Si el agente sigue abierto, su fila queda vacía. Los agentes cerrados y los temas terminados pasan a **Anteriores**, donde **Limpiar todos** los borra juntos. Un tema termina cuando nadie lo sigue o cuando un agente avisa que el trabajo está hecho; si alguien escribe, se abre de nuevo. Los agentes no pueden borrar nada, y la memoria no cambia.
  - Debajo del nombre de cada agente dice si **Escucha ahora**. Si no, recibirá tu mensaje cuando revise los suyos: capy no lo interrumpe, y **Ir a su terminal** te lleva a pedírselo.
  - Los mensajes son Markdown, con los diagramas ` ```mermaid ` dibujados. Un clic en un diagrama lo pone a su tamaño real.
  - Un archivo se adjunta por su ruta, no se copia: con el clip escribes la ruta completa. Un clic en el adjunto lo muestra ahí mismo (Markdown, imagen o texto), tal como está ahora en el disco; el botón de al lado lo abre en un panel.
  - El número junto al botón cuenta lo que los agentes te escribieron a ti (`tell user`) y no has visto.
- En la consola, un texto de varias líneas dado como `-` se lee de la entrada estándar.
- Las marcas se ven sobre el árbol del explorador: un clic abre el archivo y `×` quita la marca. Se van también al cerrar la terminal que las puso.
- Ningún comando ejecuta programas, devuelve el contenido de archivos o terminales (salvo la memoria del Space), borra tus archivos ni cambia ajustes.
- Funciona en Spaces de este equipo, no en los SSH ni en `capy-web`.
- Las skills [`capy-ui`](../skills/capy-ui/SKILL.md) (lo que se muestra en la ventana) y [`capy-bus`](../skills/capy-bus/SKILL.md) (memoria, tareas y mensajes, también con la ventana cerrada) enseñan lo mismo a un agente sin MCP; se instalan con `--skills` ([Skills para tus agentes](#skills-para-tus-agentes)).

> Esta versión cambia el protocolo con `capyd` (v5). Si quedó corriendo un `capyd` anterior, capy lo avisa: cierra sus terminales y ejecuta `pkill capyd`.

## Visores

- Abrir un archivo elige el visor por extensión; el resto va al editor.
  - **Markdown** (`.md`): vista previa con selección y copia de texto, búsqueda en el documento (`Ctrl+F` o botón de lupa, con `Enter`/`Shift+Enter` o `F3`/`Shift+F3` para navegar, `Aa` y `Esc` para cerrar), GFM (tablas, listas de tareas, alertas, notas al pie), resaltado de código con botón «Copiar», diagramas Mermaid (cargados bajo demanda), zoom del panel (`Ctrl+rueda`) y botón **GitHub** opcional en la cabecera para renderizar con la API de GitHub (`POST /markdown`, usando `gh api` si está autenticado o `curl` como respaldo, hasta 400 KB) y su hoja de estilos oficial (`github-markdown-css`). Del HTML crudo solo pasan etiquetas de maquetación seguras, nunca scripts. Los enlaces a archivos se abren en capy y los `https` en un panel de navegador; un `http` pasa a `https`, salvo el de esta máquina.
    - **Tablas y diagramas anchos:** una tabla más ancha que el texto sale de la columna y usa todo el ancho del panel; las angostas y las que están dentro de listas, citas o alertas no cambian (se desplazan en horizontal). Arrastra el borde derecho de un encabezado para cambiar el ancho de esa columna; doble clic en el borde la vuelve a automático. Con una celda enfocada, «Tabla: redimensionar columna» en la paleta enfoca el borde de esa columna (sin atajo por defecto); en el borde, las flechas izquierda y derecha lo mueven de a 16 px (`Shift` de a 64 px), `Enter` lo restablece y `Esc` vuelve a la celda. El botón de la tabla alterna entre «Ajustar texto» (varias líneas) y «Cortar» (una línea con «…», con el texto completo en el tooltip), y su valor inicial sale de `"markdown.tableCells"` (`"wrap"` por defecto o `"truncate"`). Los anchos y esa elección se guardan en el estado del panel, nunca en el archivo `.md`, y se conservan al recargar. Un clic sobre una tabla o un diagrama Mermaid (o el botón de expandir que aparece al pasar el mouse) la abre en una **vista expandida** que cubre toda la ventana: la tabla sin límite de ancho, con desplazamiento en ambos ejes, la fila de encabezado fija y los mismos controles de columnas y ajuste; el diagrama con zoom (botones de alejar y acercar, `Ctrl+rueda`), «Ajustar» y arrastre. No se abre si el clic seleccionó texto, arrastró, fue un doble clic o cayó en un enlace o botón. `Esc` o el botón de cerrar la cierran; un enlace de la tabla expandida la cierra antes de abrirse.
  - **Imágenes y SVG**: modos «Ajustar» y 100%, con zoom por `Ctrl+rueda`. En los SVG, «Ver código».
  - **CSV/TSV**: tabla virtualizada que detecta el separador. Muestra hasta 5000 filas x 60 columnas. «Editar como texto» lo abre en el editor.
  - **PDF**: pdf.js se carga solo al abrir un PDF y dibuja una página a la vez. Se navega con los botones de página o `PageUp`/`PageDown`, con zoom y ajuste al ancho.
- **HTML** (`.html`, `.htm`, `.xhtml`) y **JSON** (`.json`, `.geojson`, `.webmanifest`) se abren en el editor, porque se editan seguido; «Vista previa» abre su visor:
  - **HTML**: muestra la página sin scripts ni red, aislada en un `iframe` sin permisos. Solo se ven el marcado, los estilos en línea y las imágenes o fuentes incrustadas (`data:`); las imágenes relativas y las hojas de estilo externas no cargan, y una página que se arma con JavaScript queda en blanco. Los enlaces y formularios no navegan. Hasta 2 MB. Ver [security.md §3](security.md#3-contenido-no-confiable).
  - **JSON**: árbol plegable y virtualizado (hasta 5000 filas visibles), con «Expandir todo» (con tope), «Plegar todo» y «Copiar formateado». Si el JSON no es válido, indica la línea y la columna del error. Un `.json` de más de 200 KB o minificado en una sola línea larga (más de 500 caracteres) se abre directo en este visor, salvo que se abra en una posición concreta (desde la búsqueda, por ejemplo) o que se vuelva al texto con el botón «Raw» del visor.
- En el editor, «Vista previa» (barra inferior) abre el visor al lado. Si el editor rechaza un binario, ofrece abrirlo en el visor o con la aplicación del sistema.
- Los visores se recargan solos cuando el archivo cambia en disco, también si cambió mientras estaban en otra pestaña, otro espacio o con la ventana sin foco (se verifica al volver). Si la recarga falla, siguen mostrando la versión anterior con el aviso «El archivo cambió en disco: estás viendo una versión anterior» y el botón **Refrescar**.
- El editor, Markdown, CSV, JSON y PDF recuerdan dónde estabas: al cambiar de pestaña y volver (o al mover el panel) siguen en la misma sección, fila o página. En Markdown la posición se ancla al título más cercano, así que se mantiene aunque los diagramas o imágenes cambien de alto al cargar.

## Notas (`.carpi`)

Una nota es texto con formato, imágenes, tablas e historial en un solo archivo `.carpi`. Las notas `.capynote` de versiones anteriores se abren y guardan igual. El formato se describe en [`notes.md`](notes.md).

- **Crear:** «Nueva nota…» en el menú contextual de una carpeta del explorador crea el archivo ahí. «Nueva nota» en la paleta abre una nota sin guardar: vive solo en su carpeta temporal (sobrevive a reiniciar capy) y `Ctrl+S` pregunta dónde guardarla. No tiene atajo.
- **Formato** (con el foco en la nota):
  - `Ctrl+B`, `Ctrl+I`, `Ctrl+U` y `Ctrl+E`: negrita, itálica, subrayado y código. `Alt+Shift+5` tacha.
  - `Ctrl+K` pone un enlace y `Ctrl+\` limpia el formato.
  - `Ctrl+Alt+0..6` cambia entre párrafo y títulos.
  - `Ctrl+Shift+7`, `Ctrl+Shift+8` y `Ctrl+Shift+9`: lista numerada, de viñetas y de checks.
  - `Tab` y `Shift+Tab` (o `Ctrl+]` y `Ctrl+[`) sangran las listas.
- **Markdown al escribir:** `# `, `- `, `1. `, `[] `, `> `, `` ``` `` y `---` al inicio de un bloque, y `**x**`, `*x*`, `~~x~~` y `` `x` `` en línea.
- **Imágenes:** pegarlas, arrastrarlas desde el explorador o el sistema operativo, o usar el botón «Imagen». En el texto se ven como «Imagen #N»; al pasar el mouse se muestra la vista previa. «Ver imágenes» las muestra a tamaño completo. Un clic edita el pie y doble clic la abre en la nota. Pasar de 20 imágenes o insertar una de más de 10 MB pide confirmación antes de continuar.
- **Tablas:** con el cursor en una celda, la barra permite agregar o quitar filas y columnas, alternar «Ajustar texto» / «Cortar» las celdas (en una línea con «…» y el texto completo en el tooltip) y quitar la tabla. Arrastra el borde derecho de una celda de la primera fila para cambiar el ancho de su columna; doble clic lo vuelve a automático. Con el cursor en una celda, el comando «Tabla: redimensionar columna» de la paleta enfoca el borde de esa columna (sin atajo por defecto): en el borde, las flechas izquierda y derecha mueven 16 px (`Shift` 64 px), `Enter` lo restablece y `Esc` vuelve al cursor. Los anchos y el ajuste se guardan en la nota (con deshacer y rehacer) sin cambiar `note.md`.
- **Video y audio:** se insertan igual que las imágenes (botón «Imagen», pegar o arrastrar) y se ven como «Video #N» o «Audio #N». Al pasar el mouse el video se reproduce mudo; con doble clic o «Reproducir» se abre un reproductor. **Editar video**, en la misma vista previa, permite cortar trozos, dibujar encima, recortar la imagen y comprimirlo; aparece solo si el sistema tiene los códecs que hacen falta. Superar video 50 MB, audio 20 MB, 80 bloques, tabla 25×10, 200 000 caracteres o 250 MB en la nota pide confirmación. Una nota con video o audio pasa al formato v4.
- Antes de abrir una nota con umbrales superados (tamaño, adjuntos, ratio o un archivo grande) capy muestra los tamaños y pide confirmación con «Abrir igual» o «Cancelar»; al cancelar no se extrae nada de la nota. Solo bloquea lo que pone en riesgo el dispositivo: rutas inseguras, falta de espacio libre, cabeceras zip que mienten o una versión más nueva.
- **Adjuntos:** lista las imágenes, videos, audios y textos pegados con su número, miniatura y tamaño. Un clic lleva al adjunto.
- **Pegar:** el HTML y el markdown de varias líneas se convierten en bloques. `Ctrl+Shift+V` pega texto plano. Un texto plano de 8 líneas o más (o más de 1200 caracteres) queda plegado como «Texto pegado #N · X líneas»; un clic lo despliega. En el markdown y el prompt sale como bloque de código.
- **Guardar** (`Ctrl+S`) y **Deshacer** (`Ctrl+Z`, `Ctrl+Y`). Los cambios sin guardar se recuperan al reabrir la nota o capy (los checkpoints de historial que no llegaste a guardar no se conservan).
- Si la nota se guardó con una versión más nueva, se abre en solo lectura: no se puede editar ni guardar y el historial queda desactivado.
- **Historial:** se guarda un checkpoint a los 700 ms sin escribir, hasta 80, y viaja dentro del archivo. Desde «Historial» se salta a cualquiera, también de sesiones anteriores. Funciona siempre, sin necesidad de tener `git` instalado.
- **Exportar prompt:** escribe `prompt.md` con sus imágenes en `/tmp/capy-prompts/`. El botón «Exportar prompt» copia la ruta de `prompt.md`; «Pegar en la terminal de un agente» pega el markdown en la terminal del agente (pide confirmación y no envía Enter).
