# Entorno de desarrollo

## 1. Regla base

**Nada se instala en el host y no se llama a `docker` directo.** Todo se compila y prueba en un devcontainer manejado con `devcontainer-cli`. El repo se monta en `/workspaces/capy` dentro del contenedor (no en la ruta del host). `devcontainer.config.json` y `.dc_*/` son locales y están en `.gitignore`.

capy depende del checkout hermano de carpinote (`../capynote`, montado en `/workspaces/capynote` en el mismo contenedor): los crates `carpinote-core`/`carpinote-history` por ruta relativa y los paquetes JS `packages/editor` y `packages/core-wasm` por `link:` en `app/package.json` (D51). La revisión de carpinote que consume capy está fijada en `.capynote-rev` (un commit completo); el checkout hermano debe tener `git -C ../capynote rev-parse HEAD` igual a ese archivo, y CI lo clona en `../capynote`, comprueba el HEAD y falla si no coincide antes de compilar carpinote y capy. No se modifica carpinote desde capy; los bugs del paquete se reportan allí.

## 2. Contenedor

```bash
# Crear (una vez): Rust, Node, pnpm, C/C++ y las librerías de Tauri/WebKitGTK + Xvfb
devcontainer-cli agent create --modules rust,nodejs,pnpm,c-cpp --script .devcontainer-scripts/tauri-deps.sh:build
```

`.devcontainer-scripts/tauri-deps.sh` instala `libwebkit2gtk-4.1-dev`, GTK, `librsvg2-bin` (`rsvg-convert` para los íconos), Xvfb, `xdotool` y utilidades de X11 para el bench.

Todos los comandos se corren así:

```bash
devcontainer-cli agent exec -w -- bash -lc 'builtin cd /workspaces/capy && <comando>'
```

## 3. Compilar

| Paso | Comando | Notas |
| --- | --- | --- |
| Dependencias y build de carpinote | `git -C ../capynote rev-parse HEAD` (debe coincidir con `.capynote-rev`) y `cd ../capynote && pnpm install && pnpm -r build` | **Antes de compilar capy**: genera `packages/core-wasm/pkg/` (el `.wasm` que Vite sirve y empaqueta en `app/dist` y `capy-web`) y `packages/editor/dist/`. Sus salidas están ignoradas por git; el chequeo de `core-wasm` exige `wasm-bindgen` CLI de la versión fijada en el `Cargo.lock` de carpinote. |
| Dependencias del frontend | `cd app && pnpm install` | Los `link:` relativos apuntan a `../capynote/packages/{editor,core-wasm}` (desde `app/`, `../../capynote/...`). |
| Frontend | `cd app && pnpm build` | `prebuild` corre `scripts/icons.mjs` (regenera `app/public/icons/`). Deja `app/dist`, incluido el `.wasm` de `carpinote-core-wasm` con su MIME (`application/wasm` en `capy-web`). |
| Binarios | `cargo build --release` | **Siempre después de `pnpm build`**: Tauri embebe `app/dist` y `include_dir!` embebe `plugins/`. |
| Tests | `cd app && pnpm test` y `cargo test --workspace` | Ver [testing.md](testing.md). Los tests del editor de carpinote corren aparte en `../capynote` (`pnpm test`). |
| Bench | `bench/bench.sh` | Bajo Xvfb, en release. |

Los binarios quedan en `target/release/capy` y `target/release/capyd`. `capy` corre en el host si tiene `libwebkit2gtk-4.1` (Linux Mint 22 / Ubuntu 24.04 ya la traen).

## 4. Probar en el host

- Relanzar la UI está permitido: `pkill -x capy` y volver a abrir `target/release/capy`. **Nunca** `pkill -f` con rutas (mataría otros procesos).
- **Nunca matar ni reiniciar `capyd` sin preguntar:** cierra todas las terminales y agentes del usuario. Si un cambio de protocolo lo exige, pedirlo explícitamente.
- Un build local nunca se auto-actualiza (no tiene `CAPY_RELEASE`), usa siempre el ícono de pruebas con casquito de obra (`assets/app-icons/testing.svg` para la ventana y `assets/capy-testing.svg` en la UI), fija `WM_CLASS = "capy-testing"` y título `"capy (testing)"` para distinguirse en Alt-Tab/panel, y nunca sobrescribe los íconos de escritorio instalados.
- Para levantar una instancia temporal sin tocar el `capy`/`capyd` principal del usuario, aislar `XDG_RUNTIME_DIR` (`chmod 700`), `XDG_STATE_HOME` y `XDG_CONFIG_HOME` en una carpeta temporal (`/tmp/capy-test-…`). Ver [testing.md §4](testing.md#4-instancias-temporales-y-builds-locales).

## 5. Variables de entorno

| Variable | Efecto |
| --- | --- |
| `CAPY_GPU_COMPOSITING=1` | Reactiva el compositing de WebKit (por defecto se pone `WEBKIT_DISABLE_COMPOSITING_MODE=1`, D17) |
| `CAPY_BENCH` y `CAPY_BENCH_*` | Marcas y escenarios del bench ([testing.md §3](testing.md#3-puertas-de-rendimiento)) |
| `CAPY_RELEASE` | Solo en compilación, lo pone CI: habilita la auto-actualización |
| `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `XDG_RUNTIME_DIR` | Ubicación de config, estado y sockets ([architecture.md §3](architecture.md#3-persistencia-y-configuración)) |

## 6. Problemas comunes

| Síntoma | Causa y solución |
| --- | --- |
| La UI dice que el protocolo no coincide | Quedó corriendo un `capyd` de otra versión. Pedir al usuario permiso para cerrarlo (cierra sus terminales). |
| `Cannot find module 'carpinote-editor'` / error al resolver `@/` del editor | Falta `cd ../capynote && pnpm -r build` (y `pnpm install` en `app`), o el checkout hermano no está montado en `/workspaces/capynote`. |
| `failed to fetch Wasm` o falta `carpinote_core_wasm_bg.wasm` | Compilar carpinote antes que capy (`pnpm -r build` en `../capynote`); los tests del host leen el `.wasm` generado en `packages/core-wasm/pkg/`. |
| CI falla porque el HEAD de carpinote no coincide | Actualizar el checkout a `git -C capynote checkout --detach $(cat .capynote-rev)`; si el pin debe cambiar, actualizar `.capynote-rev` en el mismo commit que adapta capy. |
| Un plugin no refleja el cambio | El binario se compiló antes de `pnpm build` o con un archivo de `plugins/` viejo. Recompilar en orden. |
| Faltan íconos de archivos | `app/public/icons/` se genera: correr `pnpm build` (o `pnpm icons`). |
| Ventana en blanco o CPU alta con NVIDIA | Revisar que no esté `CAPY_GPU_COMPOSITING=1`. |
