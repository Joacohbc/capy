# Plugins

Plugins **de confianza** (solo propios, D5): módulos ES con un manifiesto cuyos permisos se aplican en Rust (`crates/capy-host/src/plugins.rs`, igual en el escritorio y en `capy-web`). Aportan **secciones del sidebar**, **tipos de mascota** y **tilesets** (D29); por eso las notas son un panel nativo (D21).

## 1. Carga

- **Incluidos:** `plugins/<id>/` en el repo, embebidos en el binario con `include_dir!` y escritos en `$XDG_STATE_HOME/capy/plugins/` en cada arranque (solo los archivos que cambiaron). Así pueden traer scripts auxiliares (como `ai-usage/collect.mjs`).
  - **Consecuencia:** hay que correr `pnpm build` antes de `cargo build`, y un archivo de plugin modificado por un test queda horneado en el binario.
- **Del usuario:** `~/.config/capy/plugins/<id>/`. Reemplazan a un incluido con el mismo id.
- **Desactivar:** `"plugins.disabled": ["docker-monitor"]` en `settings.json`.
- El id solo admite `[a-z0-9-]`, hasta 64 caracteres, y **debe coincidir con el nombre de la carpeta**; si no, el plugin se ignora.
- Los archivos se sirven por `capy-plugin://<id>/<ruta>` en el escritorio y por `/capy-plugin/<clave>/<id>/<ruta>` en `capy-web` (la clave es aleatoria, una por dispositivo y por arranque, y llega solo en el `hello`, después de entrar). Ambos usan `Plugins::asset`: `..` (también codificado como `%2e%2e`), rutas absolutas y cualquier escape de la carpeta se rechazan (`inside()`). `_appicon/<programa>` sirve el ícono de escritorio de un programa. La UI arma las URLs con `pluginUrl()` (`app/src/plugins/url.js`); un plugin usa rutas relativas y funciona igual en los dos.
- En `capy-web` los incluidos se escriben en `$XDG_STATE_HOME/capy/web/plugins/`, aparte de los del escritorio, para que dos versiones distintas no se pisen; los del usuario son los mismos.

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

`order` ordena las secciones (menor primero, 100 por defecto). `runsOn` dice dónde corren `exec` y `system` en un espacio SSH: `"space"` (por defecto, la máquina del espacio activo) o `"local"` (siempre este equipo, para datos de la cuenta o scripts de la carpeta del plugin, como `ai-usage`). Rust lo impone en `plugin_exec`, `sys_snapshot` y `sys_ports`: la UI no puede mandar un plugin `local` a un host remoto. Cuando hay algún espacio remoto, el encabezado de cada sección muestra de qué máquina vienen sus datos. `main` es `index.js` por defecto y solo se importa si el plugin aporta secciones (`needsModule`): un plugin que solo trae mascotas no tiene código.

### Mascotas (`contributes.pets`)

```json
"contributes": { "pets": [{
  "id": "capybara", "name": "Capibara", "sprite": "capybara.svg", "frame": [32, 24], "scale": 2, "speed": 22,
  "animations": {
    "idle": [{ "row": 0, "frames": 16, "fps": 10, "weight": 5 }, { "row": 3, "frames": 16, "fps": 12, "loop": false }],
    "walk": [{ "row": 5, "frames": 8, "fps": 12, "weight": 3 }, { "row": 6, "frames": 8, "fps": 18, "speed": 2.2 }]
  }
}] }
```

```json
"contributes": { "pets": [{
  "id": "frog", "name": "Rana", "frame": [40, 36], "scale": 1, "speed": 20,
  "animations": {
    "idle": [{ "svg": "frog/idle.svg", "duration": 3, "weight": 5 }, { "svg": "frog/look.svg", "duration": 2.6, "loop": false }],
    "walk": { "svg": "frog/walk.svg", "duration": 0.6 }
  }
}] }
```

- Cada variante se dibuja de una de dos formas:
  - **Fila de un sprite sheet** (`row`, `frames`, `fps`): un PNG o SVG en `sprite`, dentro de la carpeta del plugin, con una fila por variante y los frames de izquierda a derecha. Se sirve por `capy-plugin://<id>/<sprite>`.
  - **SVG vivo** (`svg`, `duration`): un `.svg` por variante, animado con `@keyframes` de CSS dentro del archivo, que capy muestra como `<img>` del tamaño del frame (D36): no corre ningún script ni carga nada externo. Cada vez que la mascota entra en un estado el archivo se carga de nuevo y la animación vuelve a empezar; conviene animar por pasos (`steps()`), porque una animación continua se repinta en cada frame y cuesta mucha más CPU; una variante con `loop: false` termina su estado a los `duration` segundos. Una mascota sin `sprite` solo usa sus SVG vivos e ignora las variantes de filas.
- El dibujo mira a la derecha (para caminar a la izquierda se espeja) y tiene los pies en el borde inferior del frame.
- **Animaciones:** `idle` (obligatoria), `walk`, `sit`, `sleep`, `drag`, `fall`, `land`, `eat`, `peek`, `climb` (salto de un escalón), `fly`, `swim` (nadar), `curl` (acurrucada en un almohadón) y `pet` (mientras la acarician). Las que faltan usan `idle`, salvo `climb` y `swim`, que usan `walk`, `curl`, que usa `sleep`, y `pet`, que usa `sit`.
- **Vuelo:** `"flies": true` hace que la mascota despegue seguido (`fly`), cruce la pantalla por 2–5 puntos ondulando y aterrice en otro piso.
- **Nado:** `"swims": true` hace que la mascota se meta al agua (`swim`) y nade ida y vuelta; sin él la evita y, si cae, nada a la orilla y sale. Dibuja `swim` con la línea del agua a un 40 % de la altura desde abajo: esa parte queda recortada.
- **Dieta:** `"diet": ["fish", "milk"]` lista las categorías de comida que come (hasta 8). Sin `diet` come cualquier comida.
- **Nombres traducidos:** `name` (de mascotas, tilesets, tiles y estructuras) puede ser un texto o `{ "es": "Gato negro", "en": "Black cat" }`; se usa el idioma de la UI, si no el español y si no cualquiera. Estados en [domain-model.md §6](domain-model.md#6-mascotas).
- **Variantes:** cada animación es un objeto o una lista de variantes.
  - `weight`: probabilidad relativa.
  - `loop: false`: se reproduce una vez y termina el estado.
  - `speed`: multiplica la velocidad al caminar.
- **Límites** (`app/src/pets/spec.js`, `PET_LIMITS`):
  - frame de 8 a 128 px;
  - como máximo 16 frames y 8 variantes por animación;
  - `fps` de 1 a 24;
  - `duration` de un SVG vivo de 0,1 a 30 s;
  - `weight` de 0,01 a 100;
  - `speed` de la variante de 0,25 a 4;
  - `scale` de 1 a 4;
  - `speed` de la mascota de 5 a 80 px/s;
  - `sprite` y `svg` sin `..`, sin ruta absoluta y sin URL; `svg` termina en `.svg`.
- **Validación:** Rust pasa las entradas sin tocarlas (`serde_json::Value`). La UI descarta las inválidas y lo avisa.
### Tiles (`contributes.tiles`)

```json
"contributes": { "tiles": [{
  "id": "meadow", "name": "Pradera", "sprite": "tiles.svg", "size": 16,
  "tiles": [{ "id": "grass", "name": "Pasto", "col": 0, "row": 0, "under": "dirt" }, { "id": "dirt", "name": "Tierra", "col": 1, "row": 0 },
            { "id": "flower", "name": "Flor", "col": 9, "row": 0, "solid": false }]
}] }
```

- **Sprite sheet** PNG o SVG con celdas de `size` × `size` (de 8 a 64), dibujadas siempre a 16 px. Hasta 64 tiles por tileset.
- **Tipo de tile:** `<plugin>/<tileset>/<tile>`.
- **Campos del tile:**
  - `solid: false` lo hace decorativo (no es piso).
  - `food` lo hace comida: decorativo, las mascotas van a comerlo (animación `eat`) y desaparece. `food: "<categoría>"` (`[a-z0-9-]`) solo lo comen las mascotas con esa categoría en su `diet`; `food: true` lo come cualquiera.
  - `liquid: true` lo hace agua: no es sólido, y la superficie de cada tramo (los que no tienen agua encima) es un piso al que solo entran las mascotas con `swims`.
  - `rest: true` lo hace un lugar para descansar (almohadón, canasta): decorativo, las mascotas van y se acurrucan encima (`curl`).
  - `under` nombra otro tile del mismo set, que se dibuja cuando hay uno sólido encima (o, en el agua, cuando hay más agua encima: la superficie se vuelve agua profunda).
  - Validación en `parseTileset` (`app/src/pets/spec.js`, `TILE_LIMITS`).

### Estructuras (`contributes.structures`)

```json
"contributes": { "structures": [{
  "id": "house", "name": "Casita",
  "tiles": [[3, 0, "meadow/wood"], [1, 2, "meadow/brick"], [0, 5, "meadow/grass"]]
}] }
```

- Construcciones ya hechas que el usuario coloca desde el menú «Estructuras» del modo construcción.
- `tiles`: `[columna, fila, tipo]` desde la esquina superior izquierda. El tipo es `<tileset>/<tile>` del mismo plugin o un tipo completo `<plugin>/<tileset>/<tile>`.
- Límites (`STRUCTURE_LIMITS`): hasta 128 × 128 celdas y 2000 tiles. Validación en `parseStructure`.

- **Skill de usuario:** [`skills/pet-creator`](../skills/pet-creator/SKILL.md) crea o adapta mascotas y tilesets. Su `validate.mjs` repite estos límites, y `app/src/pets/pets.test.js` comprueba que coincidan; además comprueba que cada SVG vivo exista y no tenga scripts ni referencias externas. Las mascotas, la pradera y las estructuras incluidas se generan con `skills/pet-creator/examples/pets.py`, que escribe `plugin.json` y usa `rig.py` (motor: un rig de partes cuyas poses se muestrean en `@keyframes`), `four_legs.py`, `birds.py`, `critters.py` y `tiles.py`.

## 3. API `capy`

Cada sección exporta `mount(section, el, capy)` y devuelve una función de limpieza. Construida en `app/src/plugins/host.js`:

| Miembro | Qué hace |
| --- | --- |
| `id`, `dir`, `lang`, `t(es, en)` | Identidad, carpeta, idioma de la UI y elección de texto propio del plugin ([i18n.md §3](i18n.md#3-plugins)). |
| `exec(argv, { cwd })` | Corre un programa **sin shell**, con tope de 60 s (20 s en un host SSH) y 4 MB de salida. En un espacio SSH corre en el servidor (según `runsOn`) y muere con el worker que lo lanzó. Resuelve el programa también en `~/.local/bin`, `~/.cargo/bin`, nvm y fnm, porque un lanzador de escritorio tiene un `PATH` corto. |
| `system.snapshot()`, `system.ports()` | Muestras de `capy-core::sysinfo` (CPU, PSS por app, puertos). |
| `terminal.open(...)` | Abre una terminal con `argv` citado para la shell (`shellQuote`). |
| `openUrl`, `canOpenWebLauncher()`, `openWebLauncher` | `openUrl` abre un link fuera de capy. `openWebLauncher(url?)` abre el diálogo «Abrir una página»; en `capy-web`, donde un plugin no puede abrirlo (`canOpenWebLauncher()` es falso), el link se abre fuera. |
| `canOpenPanel()`, `openPanel(url)` | Abrir una página (`https`, o `http` de esta máquina) en un panel de navegador (D61). `canOpenPanel()` sigue la regla de `canExpose()`; si es falso, `openPanel` no abre direcciones de esta máquina y devuelve `false`. Como `openUrl`, no pide permiso. |
| `canExpose()`, `openExpose({ port, bind?, addr?, name? })`, `exposedPorts()` | Exponer un puerto de esta máquina con Tailscale o Cloudflare (D48, [web.md §5](web.md#exponer-puertos-de-desarrollo-d48)). `canExpose()` es verdadero solo en el escritorio y si la sección muestrea esta máquina, no la de un espacio remoto. `openExpose` valida el objeto (`exposeTarget`) y solo abre el diálogo; devuelve `false` si no puede. `exposedPorts()` da `[{ port, kind, url, protected }]` (vacío donde no se puede) y, de paso, cierra las exposiciones cuyo servidor dejó de escuchar. |
| `notice`, `confirm` | Avisos y confirmaciones de la app. |
| `watch(key, spec, cb)` | **Forma preferida para datos periódicos.** Suscribe a muestras que toma la máquina del espacio (o este equipo, según `runsOn`) y que llegan solo cuando cambian: `spec` es `{ exec: argv }` o `{ system: "snapshot" \| "ports" }`, más `every` (ms, mínimo 1000) y opcional `wake` (argv de larga duración cuyas líneas adelantan la muestra, p. ej. `docker events`). `cb({ value })` o `cb({ error })`. Cada cliente (la ventana del escritorio o cada pestaña de `capy-web`) tiene su propia suscripción; se pausa con la ventana oculta y se da de baja al desmontar o al cerrar la ventana o la pestaña. Rust exige `exec:<programa>` para el comando y para `wake`, y `system` para las muestras de sistema. |
| `every(ms, fn)` | Timer (mínimo 500 ms) que **no corre con la ventana oculta**, **salta el tick si la vuelta anterior sigue pendiente** (`nonOverlapping`) y se limpia solo al desmontar. |
| `storage.get/set` | `localStorage` con prefijo del plugin, máximo 64 KB por clave. |
| `events.on/emit` | Bus compartido entre plugins. |
| `section.setBadge`, `setActions`, `mode`, `onMode` | Encabezado de la sección y modo `full` / `compact` (plegada, una línea) / `rail` (sidebar de íconos). |
| `kit` | ui-kit DOM (`h`, `render`, `row`, `meter`, `chip`, `tabs`, `sparkline`, `fmtBytes`…) con `kit.css` sobre los tokens de [design.md](design.md). `row({ actions: [{ glyph, title, run }] })` agrega botones sobre el final de la fila, visibles al pasar el mouse o con foco, cuyo clic no dispara el `onClick` de la fila; `tag(texto, tono)` admite los tonos `accent`, `ok` y `warn`; `glyph(nombre, tamaño)` dibuja un ícono de la interfaz: `cpu`, `gauge`, `clock`, `calendar`, `share`, `globe`, `panel`, `chevronDown`, `chevronRight`, `play` y `refresh` (`KIT_GLYPHS`, [design.md §5](design.md#5-íconos)). |

## 4. Reglas de recursos

- Todas las cachés tienen tope.
- Sin timers mientras la sección está oculta: usar `capy.watch` para datos periódicos (los muestrea la máquina del espacio y empuja cambios) o `capy.every` para trabajo local, nunca `setInterval` directo.
- Una sección se desmonta cuando la barra se oculta; la función devuelta por `mount` debe soltar todo.
- El trabajo pesado va en un proceso aparte (ejemplo: `ai-usage` corre `collect.mjs` con `node` para que logs de cientos de MB nunca entren al heap de la UI).
- Pedir solo los campos que se usan: `docker ps --format '{{json .}}'` hace que el daemon calcule el tamaño de cada contenedor (`size=1`) y puede tardar minutos; `docker-monitor` usa `PS_FORMAT` con los campos que parsea.
- La lógica de parseo va en un módulo puro con tests (ejemplo: `plugins/docker-monitor/parse.js`, probado en `app/src/plugins/plugins.test.js`).

## 5. Plugins incluidos

| Plugin | Permisos | Fuente de datos |
| --- | --- | --- |
| `system-monitor` | `system`, `exec:df` | `capy.watch` de `/proc` vía `capy-core::sysinfo` cada 2 s (PSS por app agrupada por proceso padre) y `capy.watch` de `df -B1 -l --output=…` cada 30 s (`DF_ARGV`, con `-x` para los tipos virtuales). `plugins/system-monitor/disks.js` (puro, con tests) elige un disco por dispositivo, hasta `MAX_DISKS` (4): `/`, `/home` y luego los más llenos, sin `tmpfs`, `squashfs`, `overlay`, `efivarfs` ni montajes en `/boot`, `/snap`, `/run`…; la ocupación es usado / (usado + libre), como el `Use%` de `df`. Se lee `stdout` aunque `df` salga con código 1 (un montaje ilegible); sin `df` de GNU no hay medidores. |
| `ports-monitor` | `system` | `capy.watch` de los sockets en escucha de `/proc/net` con su programa dueño; solo llega cuando la lista cambia. Con `capy.canOpenPanel()`, los puertos HTTP tienen la acción **Abrir en un panel** (D61). Con `capy.canExpose()`, los puertos TCP con proceso en `127.0.0.1`, `::1` o todas las interfaces tienen la acción **Exponer el puerto (Tailscale, Cloudflare)…**, y con cada muestra pide `capy.exposedPorts()` para marcar los expuestos con la etiqueta «expuesto» (`warn` si es público). |
| `docker-monitor` | `exec:docker`, `terminal` | `capy.watch` de `docker ps` (solo los campos parseados) que despierta con `docker events` de ciclo de vida o cada 60 s, y de `docker stats` cada 10 s; si `stats` falla conserva la última muestra; logs y shell en una terminal. |
| `ai-usage` | `exec:node`, `runsOn: local` | `claude -p /usage` y `agy -p /usage` (sin gastar tokens) más logs locales, cada 5 min. |
| `pets` | — | Solo datos, generados por `skills/pet-creator/examples/`: diez mascotas dibujadas como SVG vivos, una carpeta cada una, en estilo geométrico plano kawaii (de perfil mirando a la derecha, con la cabeza girada tres cuartos), diseño propio del autor del proyecto: la capibara (nada; come plantas), tres gatos (naranja, negro y vaca; comen pescado, carne y leche), el perro (carne), el zorro (carne y bichos), el conejo (plantas; salta), el patito (nada; plantas, semillas y bichos), la rana (nada; bichos; salta y atrapa con la lengua) y el caracol (plantas; se esconde en su caparazón). Tienen variantes de idle, caminar, sentarse, dormir, arrastre, caída, aterrizaje, comer, asomarse, subir escalones, nadar (salvo el caracol), acurrucarse y ser acariciadas. Además, el tileset «Pradera» (plataformas, agua, tiles de descanso, decoraciones y comida: frutas y verduras, pescado, leche, atún, pollo, hueso, gusanos, moscas y semillas) y once estructuras (casita, árbol, isla flotante, escalera, puente, nubes, huerta, rincón del gato, estanque, rincón para dormir y comedero). |
