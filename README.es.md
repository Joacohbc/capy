<div align="center">

<p>
  <img src="assets/app-icons/peek.svg" width="88" alt="capy (Asoma)">
  &nbsp;
  <img src="assets/app-icons/onsen.svg" width="88" alt="capy (Onsen)">
  &nbsp;
  <img src="assets/app-icons/yuzu.svg" width="88" alt="capy (Yuzu)">
</p>

# capy

[![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)](#)
[![Tauri](https://img.shields.io/badge/Tauri_v2-24C8D8?logo=tauri&logoColor=white)](#)
[![Svelte](https://img.shields.io/badge/Svelte_5-FF3E00?logo=svelte&logoColor=white)](#)
[![Linux](https://img.shields.io/badge/Linux-FCC624?logo=linux&logoColor=black)](#)

[English](README.md) | **Español**

**Gestor de terminales liviano para agentes de IA en Linux, con editor estilo VS Code, cliente Git y plugins extensibles.**

</div>

---

## Qué es y para qué sirve

`capy` combina terminales persistentes gestionadas por un daemon en Rust (`capyd`) con un editor rápido de espacio de trabajo, para correr varios agentes de código, editar archivos y revisar diffs sin el consumo de RAM de un IDE completo.

Úsalo para:
- **Mantener vivas tus terminales y agentes**: `capyd` es dueño de cada PTY. Si cierras o recargas la ventana, las shells y agentes siguen corriendo; tras reiniciar el equipo, puedes retomar agentes (`claude`, `codex`, `agy`, `opencode`) y restaurar el historial de salida.
- **Seguir el estado de cada agente**: identifica cuándo un agente está trabajando, esperando respuesta o terminó, con notificaciones de escritorio y un atajo (`Ctrl+Shift+W`) para saltar al siguiente que espera.
- **Organizar proyectos locales y por SSH**: agrupa carpetas (locales o remotas vía SSH) en **Espacios** con pestañas, divisiones en árbol, paneles flotantes y reordenamiento por arrastre.
- **Editar, buscar y usar Git sin salir**: editor CodeMirror 6 con apertura rápida (`Ctrl+P`), búsqueda con ripgrep (`Ctrl+Shift+F`), temas de VS Code, git gutter, soporte multi-repo y worktrees, diffs por bloque, historial de commits, stash y checkout de PRs (`gh`).
- **Previsualizar archivos y tomar notas**: visores integrados para Markdown (GFM local con Mermaid y vista previa opcional con la API y estilos oficiales de GitHub), imágenes/SVG, CSV/TSV, PDF, HTML aislado (sin scripts ni red) y árbol plegable de JSON, además de notas `.carpi` en un solo archivo con multimedia, historial git integrado y exportación de prompts.
- **Navegar en un panel**: abre páginas `https`, `localhost` y sitios guardados como Gemini o Google Translate junto a tus terminales, con un navegador Chromium instalado (solo en la app de escritorio).
- **Extender la barra lateral**: plugins incluidos de System (CPU/RAM/PSS/discos), Ports, Docker, AI Usage y Mascotas opcionales, más plugins propios en módulos ES.

---

## Instalación

Linux `x86_64`. Requiere `libwebkit2gtk-4.1` (incluida en Ubuntu 24.04 / Linux Mint 22), `tar`, `sha256sum` y `curl` (o `gh`).

```bash
curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh
```

Descarga el último release, verifica el `sha256`, instala `capy` y `capyd` en `~/.local/bin` y agrega la entrada al menú de aplicaciones. Volver a ejecutarlo actualiza. Nunca usa `sudo`; si falta alguna dependencia, muestra el comando exacto para `apt`, `dnf` o `pacman` (`... | sh -s -- --check` solo revisa dependencias y los enlaces de las skills).

> Usa `CAPY_VERSION=vX.Y.Z` para una versión puntual o `CAPY_BIN_DIR` para otra carpeta. Los binarios de release buscan actualizaciones solos (configurable con `updates.mode` en `settings.json`).

### Skills para tus agentes de IA

capy trae skills que enseñan a tus agentes a usarlo: `capy-ui` (mostrarte archivos, diffs y tableros), `capy-bus` (compartir memoria, tareas y mensajes con los otros agentes), `capy-move-to-machine` (mudar trabajo a otra máquina) y `pet-creator`. Para enlazarlas en Claude Code, Codex, opencode y Antigravity:

```bash
curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh -s -- --skills
```

- **Qué hace:** instala o actualiza capy y enlaza cada skill en `~/.agents/skills` y `~/.claude/skills`. Una skill tuya con el mismo nombre queda como está.
- **Al día:** los enlaces apuntan a `~/.local/share/capy/skills`, que cada instalación y cada actualización automática reemplazan. Repite `--skills` solo cuando una versión añada o quite una skill: enlaza las nuevas y borra los enlaces de las que ya no están.
- **Comprobar:** `... | sh -s -- --check` dice si cada una está enlazada, falta, está rota o no es de capy.
- **Quitar:** al desinstalar capy se borran sus enlaces y nada más de esas carpetas.

<details>
<summary><b>Dependencias y desinstalación (local y SSH)</b></summary>

- **Recomendadas:** `git` (cliente Git e historial de notas), `curl` (auto-actualizaciones), `xdg-open` (enlaces y archivos), `fc-list` (selector de fuentes).
- **Opcionales:** `docker` (plugin Docker), `df` (discos del plugin System), `node` (plugin AI Usage), `gh` (pestaña de PRs), `code` («Abrir en VS Code»).

```bash
# Desinstalar binarios y entrada de menú (conserva ajustes y estado)
sh ~/.local/share/capy/uninstall.sh

# Desinstalación completa (detiene capyd y borra ajustes, estado y sockets; tus proyectos no se tocan)
sh ~/.local/share/capy/uninstall.sh --stop --purge

# Limpiar capyd en un servidor SSH remoto (ejecutar antes de desinstalar en local)
sh ~/.local/share/capy/uninstall.sh --remote mi-servidor --stop --purge
```

</details>

**Desde un navegador:** cada release trae también `capy-web-<versión>-linux-<arch>.tar.gz` (`x86_64`, `aarch64`, estático) con `capy-web`, `capyd` y la interfaz, para usar las terminales de una máquina Linux, como una Raspberry Pi, desde cualquier navegador. Ver [`.docs/web.md`](.docs/web.md).

---

## Primeros pasos

```bash
capy            # abre una ventana nueva
capy --focus    # trae al frente la ventana abierta (ideal para un atajo del sistema)
capy --version
```

1. **Crea un espacio**: haz clic en `+` en la barra lateral izquierda para abrir una carpeta local, o en el ícono de servidor para conectar por SSH.
2. **Abre terminales y agentes**: pulsa `Alt+N` (o ``Ctrl+` ``) para crear una terminal, o elige un agente en el menú `+` de las pestañas (primero los usados en esta máquina); `capyd` detecta los agentes automáticamente y muestra su estado en la barra lateral y las pestañas.
3. **Edita, busca y haz commit**: usa `Ctrl+P` para abrir archivos, `Ctrl+Shift+F` para buscar con ripgrep y `Ctrl+Shift+G` para abrir el panel de Git.
4. **Usa la paleta de comandos**: pulsa `Ctrl+Shift+P` para comandos, `@` (`Ctrl+Shift+O`) para cambiar de espacio o pestaña, y `>` (`Ctrl+Shift+R`) para ejecutar alias o comandos en una terminal nueva.

---

## Atajos frecuentes

Los atajos usan **tecla física** (funcionan igual en teclado US o ES) y se personalizan en `~/.config/capy/keys.json`.

| Atajo | Acción |
| --- | --- |
| `Ctrl+Shift+P` | Paleta de comandos (`@` espacios/pestañas, `>` alias/comandos) |
| `Alt+N` / ``Ctrl+` `` / `Alt+Shift+Enter` | Nueva terminal / duplicar en la carpeta actual |
| `Alt+Flechas` / `Alt+Shift+Flechas` | Enfocar / intercambiar panel |
| `Alt+\` / `Alt+Shift+Backspace` | Maximizar / cerrar panel |
| `Ctrl+T` / `Ctrl+W` / `Ctrl+1..9` | Nueva / cerrar / ir a pestaña |
| `Ctrl+Shift+N` / `Ctrl+PgUp/PgDn` | Nuevo espacio / cambiar de espacio |
| `Ctrl+Shift+A` / `Ctrl+Shift+W` | Lista de agentes / saltar al siguiente agente que espera |
| `Ctrl+P` / `Ctrl+Shift+F` / `Ctrl+Shift+E` | Abrir archivo / búsqueda / explorador |
| `Ctrl+Shift+G` | Panel de Git |
| `Ctrl+Shift+M` / `Ctrl+Shift+B` | Alternar modo Editor / barra de espacios |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copiar / pegar en la terminal |
| `Ctrl+rueda` | Zoom en terminal, editor o visor |

---

## Configuración y plugins

Todos los archivos de configuración viven en `~/.config/capy/` y se recargan al guardar:

- **`settings.json`** (acepta comentarios): tema (carga tus temas instalados de VS Code), `ui.language` (`"es"`, `"en"` o `null` según el sistema), ícono de la app, fuentes Monaspace / FiraCode incluidas, opciones de terminal/editor y mascotas.
- **`keys.json`**: reemplaza o desactiva (`"-"`) cualquier atajo.
- **`aliases.json`**: comandos reutilizables desde la paleta (`>`).
- **`agents.json`**: agrega detectores de agentes propios, define el comando que lanza el menú `+`, u oculta o desactiva los incluidos.
- **`plugins/<id>/`**: plugins propios en módulos ES (`plugin.json` + `index.js`) o mascotas propias (ver [`skills/pet-creator`](skills/pet-creator/SKILL.md)).

---

## Desarrollo

Todo se compila y prueba dentro del devcontainer para no instalar toolchains en el host:

```bash
devcontainer-cli agent create --modules rust,nodejs,pnpm,c-cpp --script .devcontainer-scripts/tauri-deps.sh:build
devcontainer-cli agent exec -w -- bash -lc 'cd app && pnpm install && pnpm build'
devcontainer-cli agent exec -w -- cargo build --release
devcontainer-cli agent exec -w -- bench/bench.sh
```

El binario compilado queda en `target/release/capy`.

<details>
<summary><b>Estructura del repositorio</b></summary>

| Ruta | Contenido |
| --- | --- |
| `app/src` | Interfaz Svelte 5 |
| `app/src-tauri` | Proceso UI Tauri v2 (binario `capy`) |
| `crates/` | Crates Rust del núcleo (`capy-term`, `capy-proto`, `capy-rpc`, `capyd`, `capy-core`, `capy-note`, `capy-host`, `capy-web`) |
| `plugins/` | Plugins incluidos (System, Ports, Docker, AI Usage, Pets) |
| `skills/` | Skills para usuarios de capy (`pet-creator`, `capy-move-to-machine`, `capy-ui`, `capy-bus`) |
| `bench/` | Puertas de rendimiento (`bench.sh`) y capturas bajo Xvfb (`drive.sh`) |
| `assets/` | Logo, íconos de la app y fuentes incluidas |
| `.docs/` | Manual de uso y documentación técnica |
| `.agents/` | Skills y subagentes para agentes de IA (enlazados desde `.claude/`) |

</details>

---

## Documentación

- [**`.docs/manual.md`**](.docs/manual.md) — Manual de uso completo (todos los atajos, `settings.json`, terminales persistentes, Git, visores, `.carpi`, mascotas, SSH y CLI).
- [**`.docs/`**](.docs/) — Arquitectura, protocolo del daemon, modelo de dominio, formato de notas, API de plugins, diseño, seguridad y pruebas.
- [**`.docs/third-party.md`**](.docs/third-party.md) — Fuentes, íconos y código de terceros con sus licencias.
- [**`AGENTS.md`**](AGENTS.md) — Reglas y convenciones para agentes de IA que trabajan en este repositorio.
