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
