<p align="center"><img src="assets/capy.svg" width="96" alt="capy"></p>

# capy

Gestor de terminales para agentes + editor estilo VSCode para Linux. Liviano en RAM y CPU, extensible con plugins propios.

- **Stack:** Tauri v2 · Svelte 5 · CodeMirror 6 · terminal emulada en Rust (`alacritty_terminal`) dibujada en canvas.
- **Especificación y roadmap:** [`SPEC.md`](SPEC.md) (decisiones D1–D20, criterios de aceptación, slices S0–S13).

## Estructura

| Ruta | Contenido |
| --- | --- |
| `app/src` | Interfaz Svelte |
| `app/src-tauri` | Proceso UI (binario `capy`) |
| `crates/` | Crates del núcleo (`capy-term`, `capy-proto`, `capyd`, `capy-core`) |
| `bench/` | Puertas de rendimiento (`bench.sh`) y capturas (`shot.sh`) bajo Xvfb |
| `assets/` | Logo |

## Desarrollo

Todo se compila y prueba dentro del devcontainer (no se instala nada en el host):

```bash
devcontainer-cli agent create --modules rust,nodejs,pnpm,c-cpp --script .devcontainer-scripts/tauri-deps.sh:build
devcontainer-cli agent exec -w -- bash -lc 'cd app && pnpm install && pnpm build'
devcontainer-cli agent exec -w -- cargo build --release
devcontainer-cli agent exec -w -- bench/bench.sh
```

El binario queda en `target/release/capy` y corre en el host si tiene `libwebkit2gtk-4.1` (Linux Mint 22 / Ubuntu 24.04 ya la traen).

## Variables de entorno

| Variable | Efecto |
| --- | --- |
| `CAPY_GPU_COMPOSITING=1` | Reactiva el compositing acelerado de WebKit (desactivado por defecto: ~100 MB menos con NVIDIA) |
| `CAPY_BENCH=1` | Imprime marcas de tiempo para `bench/` |

## Terminales persistentes

`capy` no es dueño de las terminales: las crea `capyd`, un daemon que la UI lanza sola la primera vez (socket en `$XDG_RUNTIME_DIR/capy/capyd.sock`, permisos `0600`, solo tu usuario). Si cierras o se cuelga la UI, las terminales y los agentes siguen corriendo; al reabrir, `capy` se reconecta con su contenido. El daemon se apaga solo tras 60 s sin terminales ni clientes.

| Atajo en la terminal | Acción |
| --- | --- |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copiar selección / pegar (pegado seguro con *bracketed paste*) |
| Clic / doble clic / triple clic + arrastrar | Seleccionar caracteres / palabras / líneas |
| Rueda, `Shift+PgUp/PgDn` | Historial (10 000 líneas) |
| `Shift` + clic | Seleccionar aunque la app capture el mouse (vim, htop) |

## Paneles, pestañas y espacios

Cada **espacio** tiene pestañas, y cada pestaña un árbol de paneles. Una terminal nueva parte el panel enfocado por su lado más largo. Todo (espacios, pestañas, splits, tamaños y terminales vivas) se restaura al reabrir.

| Atajo | Acción |
| --- | --- |
| `Alt+←↓↑→` / `Alt+Shift+←↓↑→` | Enfocar / intercambiar panel |
| `Alt+Enter` / `Alt+Shift+Enter` | Nueva terminal / duplicar en la carpeta actual |
| `Alt+Shift+Backspace` | Cerrar panel |
| `Alt+\` | Zoom del panel |
| `Alt+=` | Modo resize: las flechas mueven el borde; `Esc`/`Enter` salen |
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Shift+T` | Nueva / cerrar / reabrir pestaña |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Pestaña por uso reciente |
| `Ctrl+1..9` | Ir a la pestaña N (`9` = última) |
| `Ctrl+Shift+N` / `Ctrl+PgUp/PgDn` | Nuevo espacio / cambiar de espacio |
| `Ctrl+Alt+Shift+K` | Passthrough: todas las teclas van a la terminal |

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
| `@` (`Ctrl+Shift+O`) | Cambiar de espacio o pestaña; `Tab` alterna los filtros All / Spaces / Tabs |
| `>` (`Ctrl+Shift+R`) | Ejecutar un alias de `aliases.json` o lo que escribas en una terminal nueva |
| `/` o `~` | Archivos y rutas (llega con el editor) |

`~/.config/capy/aliases.json` usa el mismo formato que `command-aliases.json` de my-herdr (`name`, `command`, `description`, `place`: `tab`/`right`/`down`/`split`, `keepOpen`) y se recarga al guardar.
