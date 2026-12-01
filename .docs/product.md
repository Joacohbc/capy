# Producto

## 1. Problema y propósito

capy es una app de escritorio para Linux que combina **multiplexor de terminales para agentes de IA + editor estilo VS Code + git**, liviana en RAM y CPU, y extensible con plugins propios.

Nace para reemplazar a Herdr en el uso diario. Herdr es cómodo pero cerrado: se extiende con mods en un sandbox con una API limitada y depende de un producto ajeno. VS Code y las apps Electron gastan demasiada RAM.

## 2. Actor

Un único actor: **el desarrollador dueño de la máquina**, en Linux (referencia: Linux Mint 22 / Cinnamon, X11). No hay cuentas, red ni multiusuario. El daemon solo acepta conexiones del mismo uid ([security.md](security.md)).

## 3. Flujos principales

| Flujo | Qué garantiza |
| --- | --- |
| Trabajar con agentes en terminales | Las terminales viven en `capyd`: cerrar o colgar la UI no las mata. Cada terminal muestra su agente y su estado; avisa con una notificación de escritorio cuando un agente espera y su panel no está a la vista. |
| Organizar el trabajo | Espacios (una carpeta cada uno) → pestañas → árbol de paneles con auto-tiling. Todo se restaura al reabrir. |
| Editar código | CodeMirror 6 con guardado con versión esperada, hot exit, hibernación y modo vim opcional. |
| Navegar | Paleta `Ctrl+Shift+P` con 4 modos (comandos, `@` cambiar, `>` ejecutar, archivos y rutas) y `Ctrl+P` difuso. |
| Revisar y versionar | Panel git con status, diff por bloque, commit dividido, stash, grafo y PRs con `gh`. Toda acción destructiva pide confirmación en rojo. |
| Tomar notas | Notas `.capynote` con imágenes, medios, historial git y exportación como prompt para un agente. |
| Ver archivos | Visores de Markdown, imágenes/SVG, CSV/TSV y PDF. |
| Vigilar la máquina | Plugins del sidebar: sistema, puertos, Docker y cuota de IA. |

El manual de uso (atajos, ajustes, comportamiento de cada vista) vive en el [README](../README.md).

## 4. Criterios de aceptación de la v1

**Rendimiento** (con `bench/bench.sh` en build release, compositing desactivado; ver [testing.md §3](testing.md#3-puertas-de-rendimiento)):

1. Reposo, 1 espacio y 1 terminal: **≤ 250 MB de PSS total** (UI + WebKit + `capyd`).
2. Cada terminal extra vacía: **≤ +3 MB**. Con el historial lleno (10k líneas × 120 columnas): **≤ +30 MB**.
3. Editor con un archivo de 50k líneas: **≤ +60 MB**.
4. CPU en reposo: **≤ 0,5 %** de media en 30 s.
5. Velocidad de la terminal: **≥ 40 MB/s** con `yes | head -n 1000000`.
6. Latencia de tecla a pantalla: **p95 ≤ 16 ms**.
7. Arranque en frío: **≤ 1 s** con el daemon vivo, **≤ 1,5 s** sin él.

**Funcionales:**

8. Cerrar o colgar `capy` **no mata las terminales**; al reabrir vuelven espacios, pestañas, splits, terminales con su contenido y archivos con su scroll y selección.
9. Un editor con cambios sin guardar **sobrevive** a cerrar la app.
10. Los atajos no chocan con Cinnamon y todos se cambian en `keys.json`.
11. La paleta ofrece los 4 modos.
12. Explorador, pestañas, git, búsqueda y paleta usan **Material Icon Theme** con el mismo mapeo que VS Code.
13. Un tema de color de VS Code pinta el editor, el código y la paleta ANSI de la terminal.
14. El panel git confirma en rojo antes de toda acción destructiva.
15. La lista de agentes muestra el estado de cada uno y notifica cuando uno pasa a esperar fuera de la vista.

## 5. Fuera de alcance

LSP · SSH / remoto · aislamiento de plugins de terceros y marketplace · varias ventanas · Windows y macOS · imágenes dentro de la terminal (kitty/sixel) · ligaduras · minimapa · depurador.
