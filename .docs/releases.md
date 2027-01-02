# CI, releases y actualizaciones

## 1. CI

- `.github/workflows/build.yml` (reutilizable): clona carpinote en el checkout hermano `../capynote` en el commit completo de `.capynote-rev`, comprueba que `git -C ../capynote rev-parse HEAD` coincida (si no, falla), instala `wasm-bindgen-cli` de la versión del `Cargo.lock` de carpinote, ejecuta `pnpm install --frozen-lockfile && pnpm -r build` en carpinote **antes** de compilar capy, e instala las librerías de WebKitGTK, `pnpm install --frozen-lockfile`, `pnpm test`, `pnpm build`, `cargo test --workspace --release` y `cargo build --release`. El job `capyd-static` hace el mismo checkout de carpinote antes de compilar los estáticos. La URL del checkout es `https://github.com/${github.repository_owner}/carpinote.git` (coincide con el dueño de capy).
- `ci.yml`: en cada PR y push a `main`. No publica nada.
- `release.yml`: solo al empujar un tag `vX.Y.Z` y reutiliza `build.yml`, así que el release siempre usa la revisión de carpinote registrada en `.capynote-rev`.

## 2. Release

```bash
git tag v0.3.0 && git push origin v0.3.0
```

- `.github/scripts/set-version.sh` estampa la versión del tag solo en el build de CI.
- CI exporta `CAPY_RELEASE=<versión>` en compilación: es lo que habilita la auto-actualización. La auto-actualización baja exactamente `capy-<versión>-linux-x86_64.tar.gz` (no el de `capy-web` ni el de `capyd`, que terminan igual) y reemplaza `capyd`, `capy-web`, la interfaz en `~/.local/share/capy/dist` y `capy`.
- Publica `capy-<versión>-linux-x86_64.tar.gz` (con `capy`, `capyd`, `README.md` e íconos) y los binarios estáticos `musl` de `capyd` para servidores remotos (`capyd-<versión>-linux-x86_64.tar.gz` y `capyd-<versión>-linux-aarch64.tar.gz`), cada uno con su `.sha256`. Las notas listan los commits desde el tag anterior.
- Antes de etiquetar: las puertas de [testing.md §3](testing.md#3-puertas-de-rendimiento) deben pasar.
- **`capy-web` con el escritorio:** el tar de escritorio también trae `capy-web` y la interfaz en `dist/`; `install.sh` instala `capy-web` en `~/.local/bin` y la interfaz en `~/.local/share/capy/dist` (donde `capy-web` la busca), y `uninstall.sh` los borra.
- **Skills de usuario:** el tar de escritorio trae `skills/<nombre>/`, copiadas por `.github/scripts/package-skills.sh` (las carpetas de `skills/` con `SKILL.md`, sin bytecode de Python). Los tar de `capy-web` y `capyd` no las traen.
- **`capy-web`:** el job de binarios estáticos (`x86_64` y `aarch64` musl) también compila `capy-web` y publica `capy-web-<versión>-linux-<arch>.tar.gz` (con su `.sha256`) con `capy-web`, `capyd`, `README.md` y `dist/` (la misma interfaz, compilada en el mismo job). No se auto-actualiza.

## 3. Auto-actualización

Código en `app/src-tauri/src/update.rs`.

- **Quién:** solo binarios compilados por CI (`CAPY_RELEASE`). Un `cargo build` local nunca reemplaza su propio binario (D27).
- **Cuándo:** 15 s después de abrir y cada 6 h, `update_check` consulta el último release (API de GitHub vía `curl`). La paleta tiene «capy: buscar actualizaciones».
- **Modos** (`updates.mode`): `null` = auto (por defecto), `"notify"` (solo avisa; un clic instala), `"off"`.
- **Instalar:** descarga, verifica con `sha256sum -c`, extrae y reemplaza `capy`, `capyd` y `capy-web` por `rename` en su carpeta, y enteras las carpetas `dist` y `skills` de `~/.local/share/capy/` (`swap_data`; la que el tar no traiga queda como está). No toca los enlaces de skills; al abrirse, la versión nueva cambia los de una skill de capy que cambió de nombre (`relink_skills`). Si la carpeta de los binarios o la de datos no se puede escribir, pide usar `install.sh` antes de descargar nada.
- **Reiniciar** (`app.restart` en la paleta, también sin actualización; `app/src/lib/restart.js`): guarda el workspace, lanza el binario nuevo (ruta recordada al arrancar, porque `/proc/self/exe` apunta al archivo reemplazado) y cierra la ventana. Con archivos sin guardar pide guardarlos primero. Las terminales siguen en `capyd`.
- **Protocolo:** antes de instalar se pregunta al `capyd` nuevo `--protocol-version`. Si difiere, el reinicio pide confirmación y detiene `capyd` (cierra las terminales), porque el viejo rechazaría a la UI nueva. Si no responde (releases anteriores al flag), se asume el mismo ([daemon.md §2](daemon.md#2-framing-y-versionado)).

## 4. Instalación

`install.sh --web` instala solo `capy-web`, `capyd` y la interfaz desde el tarball estático (`x86_64` o `aarch64`), sin chequear WebKit ni crear la entrada de menú: para un servidor, una Raspberry Pi o un contenedor. Sin opciones, `install.sh` baja el último release (o `CAPY_VERSION`), verifica el `sha256`, deja `capy` y `capyd` en `~/.local/bin` (o `CAPY_BIN_DIR`), crea la entrada de menú, los íconos en `~/.local/share/icons/hicolor/` y copia `uninstall.sh` a `~/.local/share/capy/`. Volver a correrlo actualiza; un `capyd` en marcha sigue con la versión vieja hasta reiniciarse.

**Dependencias** (D28). El script nunca corre `sudo`: imprime el comando de apt, dnf o pacman según `/etc/os-release`. `--check` solo informa (también del estado de las skills) y sale con error si falta algo necesario.

| Grupo | Cómo se revisa | Si falta |
| --- | --- | --- |
| Necesarias | `tar`, `sha256sum`, `curl` o `gh`; las librerías con `ldd` sobre el `capy` descargado (sin `ldd`: `ldconfig -p` contra `CORE_LIBS`) | Corta **antes** de reemplazar nada. `CAPY_SKIP_DEPS=1` instala igual |
| Recomendadas (`RECOMMENDED`) | `command -v`: `git`, `curl` (el updater lo usa aunque se haya instalado con `gh`), `xdg-open`, `fc-list` | Avisa al final |
| Opcionales (`OPTIONAL`) | `command -v`: los `exec:<programa>` de los plugins incluidos, `gh`, `code` | Avisa al final |

`app/src/plugins/plugins.test.js` falla si un plugin incluido declara un `exec:<programa>` que no está en `OPTIONAL`.

**Skills** (D72). Cada instalación de escritorio reemplaza `~/.local/share/capy/skills`. Solo `--skills` las enlaza, con rutas absolutas, en `~/.agents/skills` y `~/.claude/skills`; sin esa opción el script solo la menciona si alguna skill no tiene ninguna entrada en alguna de las dos. Si una skill cambió de nombre (`RENAMED` en `update.rs` y `rename_skill` en `install.sh`, que van juntos), el enlace que capy tenía pasa al nombre nuevo sin pedir la opción: el usuario ya la había enlazado.

- **De quién es un enlace:** es de capy si su texto (`readlink`) es exactamente `<datos>/capy/skills/<nombre del enlace>`. `install.sh` y `uninstall.sh` usan esa única regla para comprobar, enlazar y borrar; cualquier otra entrada se queda. `install.sh` informa de las que tienen el nombre de una skill.
- **Repetir** `--skills` no cambia nada, salvo enlazar las skills nuevas y quitar los enlaces de capy a las que ya no existen. Una carpeta que no se puede escribir solo avisa. Con `--skills`, `XDG_DATA_HOME` debe ser una ruta absoluta.
- **Volver a una versión anterior a las skills:** quedan las instaladas y el `uninstall.sh` que sabe quitar sus enlaces.
- `--check`, `--web` y `--skills` se excluyen entre sí.

**Desinstalar.** `uninstall.sh [--remote HOST] [--stop] [--purge] [--dry-run]` detiene también `capy-web` (con `--stop`) y borra `capy`, `capyd`, `capy-web`, `capy.desktop`, los `capy.png`/`capy.svg` de `hicolor`, `~/.local/share/capy/`, los enlaces de capy a sus skills (también rotos) y la caché de binarios remotos (`~/.cache/capy`). Lo que no puede borrar lo dice, sigue con el resto y termina con error. Antes de borrar comprueba que `capyd --protocol-version` responda (no borra un `capyd` ajeno). Si `capy` o `capyd` están corriendo, corta salvo `--stop`. `--purge` también borra `~/.config/capy`, `~/.local/state/capy` (avisa cuántos backups de buffers sin guardar descarta), la carpeta de sockets (antes cierra con `ssh -O exit` las conexiones maestras de los espacios SSH), los perfiles temporales `capy-web-clean-*` y `/tmp/capy-prompts` si es del usuario. `--remote HOST` manda el mismo script por `ssh HOST sh -s` con las demás opciones (rechaza hosts que empiezan con `-`) para limpiar el `~/.local/bin/capyd` y el estado que capy dejó en un servidor; no toca la máquina local. CI arma el tar de escritorio también en cada PR (solo lo publica en un release), comprueba que trae las skills y verifica la sintaxis de los scripts con `sh -n`.

## 5. Una sola ventana enfocable

`capy --focus` (alias `--resume`) se conecta a `ui.sock` y pide traer la ventana al frente; si nadie responde, abre una ventana normal (un socket huérfano se reemplaza). En X11 el foco se pide al gestor de ventanas con `_NET_ACTIVE_WINDOW`, porque Cinnamon/GNOME/KDE ignoran el pedido de foco de una app en segundo plano.

`capy pet …` usa el mismo socket para hablar con las mascotas de la ventana abierta (sale con 0 si salió bien, 1 si capy no está abierto, no respondió o rechazó el pedido, y 2 si el comando es inválido; [domain-model.md §6](domain-model.md#6-mascotas)).

## 6. Ícono de la app

`ui.appIcon`: Asoma (`peek`, por defecto), Onsen o Yuzu. `app_icon_apply` cambia el ícono de la ventana y reescribe los de `~/.local/share/icons/hicolor/*/apps/capy.*` **solo si `install.sh` los puso ahí**, y refresca la caché de íconos. CI empaqueta los de Asoma, y son también los íconos de `tauri.conf.json`.
