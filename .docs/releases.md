# CI, releases y actualizaciones

## 1. CI

- `.github/workflows/build.yml` (reutilizable): instala las librerías de WebKitGTK, `pnpm install --frozen-lockfile`, `pnpm test`, `pnpm build`, `cargo test --workspace --release` y `cargo build --release`.
- `ci.yml`: en cada PR y push a `main`. No publica nada.
- `release.yml`: solo al empujar un tag `vX.Y.Z`.

## 2. Release

```bash
git tag v0.3.0 && git push origin v0.3.0
```

- `.github/scripts/set-version.sh` estampa la versión del tag solo en el build de CI.
- CI exporta `CAPY_RELEASE=<versión>` en compilación: es lo que habilita la auto-actualización.
- Publica `capy-<versión>-linux-x86_64.tar.gz` (con `capy`, `capyd`, `README.md` e íconos) y su `.sha256`. Las notas listan los commits desde el tag anterior.
- Antes de etiquetar: las puertas de [testing.md §3](testing.md#3-puertas-de-rendimiento) deben pasar.

## 3. Auto-actualización

Código en `app/src-tauri/src/update.rs`.

- **Quién:** solo binarios compilados por CI (`CAPY_RELEASE`). Un `cargo build` local nunca reemplaza su propio binario (D27).
- **Cuándo:** 15 s después de abrir y cada 6 h, `update_check` consulta el último release (API de GitHub vía `curl`). La paleta tiene «capy: buscar actualizaciones».
- **Modos** (`updates.mode`): `null` = auto (por defecto), `"notify"` (solo avisa; un clic instala), `"off"`.
- **Instalar:** descarga, verifica con `sha256sum -c`, extrae y reemplaza `capy` y `capyd` por `rename` en su carpeta. Si la carpeta no se puede escribir, pide usar `install.sh`.
- **Reiniciar:** guarda el workspace, lanza el binario nuevo (ruta recordada al arrancar, porque `/proc/self/exe` apunta al archivo reemplazado) y cierra la ventana. Con archivos sin guardar pide guardarlos primero. Las terminales siguen en `capyd`.
- **Protocolo:** antes de instalar se pregunta al `capyd` nuevo `--protocol-version`. Si difiere, el reinicio pide confirmación y detiene `capyd` (cierra las terminales), porque el viejo rechazaría a la UI nueva. Si no responde (releases anteriores al flag), se asume el mismo ([daemon.md §2](daemon.md#2-framing-y-versionado)).

## 4. Instalación

`install.sh` baja el último release (o `CAPY_VERSION`), verifica el `sha256`, deja `capy` y `capyd` en `~/.local/bin` (o `CAPY_BIN_DIR`), crea la entrada de menú y los íconos en `~/.local/share/icons/hicolor/`. Avisa si falta `libwebkit2gtk-4.1`. Volver a correrlo actualiza; un `capyd` en marcha sigue con la versión vieja hasta reiniciarse.

## 5. Una sola ventana enfocable

`capy --focus` (alias `--resume`) se conecta a `ui.sock` y pide traer la ventana al frente; si nadie responde, abre una ventana normal (un socket huérfano se reemplaza). En X11 el foco se pide al gestor de ventanas con `_NET_ACTIVE_WINDOW`, porque Cinnamon/GNOME/KDE ignoran el pedido de foco de una app en segundo plano.

## 6. Ícono de la app

`ui.appIcon`: Onsen (por defecto), Asoma (`peek`) o Yuzu. `app_icon_apply` cambia el ícono de la ventana y reescribe los de `~/.local/share/icons/hicolor/*/apps/capy.*` **solo si `install.sh` los puso ahí**, y refresca la caché de íconos. CI empaqueta los de Onsen.
