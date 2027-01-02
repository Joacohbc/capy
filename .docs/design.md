# Diseño visual

Aspecto curvo y minimalista (referencia: Herdr), no el de VS Code (D26). Los tokens viven en `app/src/theme.css`; **los componentes usan siempre tokens, nunca colores sueltos.**

## 1. Principios

- **Tarjetas flotantes:** cada panel es una tarjeta sobre un fondo más oscuro, con gap de 6 px, radio de 8 px y sin líneas divisorias.
- **Paleta neutra:** grises sin tinte y un solo acento azul suave. La única excepción son los íconos de Chat, Actividad, Pregunta y Tablero, con un color propio cada uno para reconocerlos entre las pestañas (D73). El tema de VS Code importado colorea solo la terminal, el código, git y los diffs; **nunca la interfaz** (variables `--term-*` y resaltado de CodeMirror, vía `app/src/lib/vscode-theme.js`). Un tema claro cambia la interfaz con `:root[data-light="1"]`.
- **Densidad aireada:** filas de 28 px; encabezados de sección pequeños y tenues.
- **Foco:** la tarjeta con foco tiene un borde claro tenue de 1 px; las inactivas, uno casi invisible.
- **Animaciones sutiles (120 ms):** solo hover, foco y abrir o cerrar secciones. Nada en bucle, cero CPU en reposo, y se respeta `prefers-reduced-motion`.
  - **Única excepción: las mascotas** (D29, [domain-model.md §6](domain-model.md#6-mascotas)).
  - Están desactivadas por defecto y se activan a pedido del usuario.
  - Animan a 30 fps como máximo mientras se mueven y en reposo solo cuando cambia su frame.
  - Se detienen con la ventana oculta y con movimiento reducido solo se sientan.
- **Números** con `font-variant-numeric: tabular-nums`.

## 2. Fuentes

Incluidas en la app (`assets/fonts/`, woff2 Regular y Bold; licencias en [third-party.md §2](third-party.md#2-recursos-incluidos-en-el-repo)). Si el sistema ya tiene una, se usa con `local()`, y solo se descargan las que se usan.

| Uso | Token | Fuente por defecto | Respaldo |
| --- | --- | --- | --- |
| Interfaz | `--font-ui` | MonaspiceXe (Xenon) | Inter Variable, `system-ui` |
| Terminal | `--font-mono` | MonaspiceRn (Radon) | FiraCode Nerd Font Mono y Nerd Fonts comunes |
| Editor | `--font-editor` | MonaspiceKr (Krypton) | FiraCode Nerd Font Mono |

Detrás de la fuente elegida siempre van las Nerd Font de respaldo (`NERD_FALLBACK` en `app/src/lib/settings.js`) para que los íconos del prompt se vean.

## 3. Tokens (modo oscuro)

| Token | Valor | Uso |
| --- | --- | --- |
| `--bg-app` | `#111113` | Fondo detrás de las tarjetas y barra de espacios |
| `--bg-card` | `#18181b` | Tarjetas (explorador, terminal, editor, git) |
| `--bg-raised` | `#202024` | Inputs, menús, paleta, tooltips |
| `--bg-hover` | `#ffffff0d` | Hover de filas y botones |
| `--bg-selected` | `#ffffff14` | Fila o espacio seleccionado, pestaña activa |
| `--line` | `#ffffff0f` | Borde de tarjetas inactivas y separadores internos |
| `--line-focus` | `#ffffff38` | Borde de la tarjeta con foco |
| `--fg` / `--fg-muted` / `--fg-faint` | `#e4e4e7` / `#8b8b93` / `#5c5c63` | Texto principal / secundario y encabezados / metadatos y barra de estado |
| `--accent` | `#7aa2f7` | Foco de inputs, selección activa, botón activo, progreso |
| `--kind-chat` / `--kind-activity` / `--kind-memory` / `--kind-question` / `--kind-board` | `#4fd6c8` / `#f5a97f` / `#a6d189` / `#c084fc` / `#f78fc4` | Ícono del Chat, la Actividad, la Memoria, la Pregunta y el Tablero (D73). Solo en el ícono, nunca como estado |
| `--danger` / `--warning` / `--success` | `#ef6b73` / `#e8b964` / `#7fc787` | Estados, con la saturación baja para no competir con el acento |
| `--radius-card` / `--radius-ctl` / `--radius-chip` | `8px` / `6px` / `4px` | Tarjetas / botones, pestañas e inputs / chips y tags |
| `--gap` | `6px` | Separación entre tarjetas y con el borde de la ventana |
| `--row-h` | `28px` | Filas de listas |
| `--ease` | `120ms ease-out` | Transiciones |
| `--shadow-pop` | `0 8px 24px #0006` | Menús, paleta y tooltips |
| `--qr-bg` / `--qr-fg` | `#ffffff` / `#000000` | Fondo y módulos de los códigos QR; iguales en todos los temas porque los lectores esperan oscuro sobre claro |

Los nombres viejos (`--bg`, `--bg-panel`, `--border`…) son alias de estos tokens; el código nuevo usa los nombres de la tabla.

Tokens de código que el tema de VS Code puede reemplazar (valores por defecto de VS Code; el modo claro cambia los de corchete y `--gutter-modified`):

| Token | Clave de VS Code | Uso |
| --- | --- | --- |
| `--gutter-added` / `--gutter-modified` / `--gutter-deleted` | `editorGutter.addedBackground` / `modifiedBackground` / `deletedBackground` | Marcas de git en el margen del editor |
| `--bracket-1..3` | `editorBracketHighlight.foreground1..3` | Corchetes por nivel; mezclados al 5–6 % son el fondo de cada nivel de sangría |
| `--bracket-unmatched` | `editorBracketHighlight.unexpectedBracket.foreground` | Corchete de cierre sin pareja |

## 4. Componentes

- **Menús de la barra superior (`ToolMenu.svelte`):** botón con ícono, `chevronDown` y su menú. Agrupan lo que abre una misma cosa (**Agentes**, capy-web). Una entrada que no se puede usar se ve atenuada y dice por qué; no desaparece. Flechas, `Inicio`/`Fin` y `Esc`, que devuelve el foco al botón. También es el título de la barra izquierda (`heading`): sin ícono, en `--fg` de 13 px y 600; las vistas son opciones (`menuitemradio`) y la que se ve lleva `check`. Debajo, en una línea de 11 px `--fg-muted`, la carpeta y su rama, con los botones que tratan de ella (`place` y `placeActions` de `Sidebar.svelte`).
- **Pestañas:** la activa es una píldora (`--radius-ctl`, `--bg-selected`, borde `--line`); las inactivas son solo texto `--fg-muted`. Llevan el ícono del panel con foco si es un Chat, la Actividad, una Pregunta o un Tablero; si no, el logo de su agente más urgente, y si no hay, el del panel (`tabIcon`). El punto de estado del agente aparece siempre. Cierran con × al hacer hover.
- **Botones del header:** ghost con ícono y texto; el activo usa `--bg-selected` y texto `--fg`.
- **Barra fijada (D74):** sus paneles son tarjetas iguales a las de la pestaña, con el mismo gap; solo el panel con el teclado lleva el borde de foco, esté en la barra o en la pestaña. Su botón usa `pin` y va entre Archivos y Git.
- **Controles de ventana propios:** `decorations: false` en Tauri; minimizar, maximizar y cerrar a la derecha del header. La zona vacía arrastra la ventana (`data-tauri-drag-region`) y el doble clic maximiza.
- **Header de un panel angosto:** por debajo de ~340 px los botones pasan a un menú «⋯». En visores y notas se pliega por pasos hasta que entre en una línea.
- **Barra de espacios:** fondo `--bg-app`; el seleccionado es un bloque `--bg-selected` con radio de 6 px. Encabezados en sans de 11 px y 600, `--fg-muted`.
- **Barra de estado:** 24 px, sobre `--bg-app`, sans de 11 px `--fg-faint`: máquina · rama · agentes a la izquierda, pista de comandos a la derecha.
- **Vista compacta (`capy-web` en un teléfono, [web.md §7](web.md#7-teléfonos-y-pantallas-táctiles)):** header de 48 px solo con íconos y pestañas que se desplazan de lado. Debajo, si la pestaña tiene varios paneles, una fila de botones de 36 px elige cuál se ve (el activo usa `--bg-selected`). Las barras laterales son cajones de hasta 380 px (88 % del ancho) con `--shadow-pop` sobre un fondo oscurecido. Los controles del panel van siempre en el menú «⋯».
- **Pantalla táctil (`html.web-touch`, `app/src/theme.css`):** filas de las barras laterales (`--list-row`, que las listas virtualizadas leen con `listRowHeight`) y botones de menú de 40 px; el historial de git conserva sus filas de 24 px porque su grafo depende de ese alto; las acciones que en el escritorio aparecen con hover están siempre visibles. Un alto máximo se calcula con `var(--app-h, 100vh)`, no con `vh`, para que el teclado no tape el diálogo.
- **Barra de teclas de la terminal:** botones de 40 px, `--bg-raised` con borde `--line`, sobre `--bg-app`; el modificador armado usa `--accent`. Se desplaza de lado si no entra.
- **Inputs, menús, paleta y tooltips:** `--bg-raised`, `--radius-ctl`, `--shadow-pop`, y foco con anillo `--accent` de 1 px.
- **Vista expandida (visor Markdown):** capa `position: fixed` movida a `<body>` (los paneles son contenedores de tamaño y recortarían un `fixed`), `z-index: 40`: sobre los paneles flotantes y las mascotas (≤ 28), debajo de la paleta, las confirmaciones y cualquier otro diálogo (≥ 50), que siguen visibles si se abren con un atajo. Es `aria-modal`: `Tab` queda atrapado dentro. Barra superior `--bg-raised` con borde `--line`, fondo `--bg`; se cierra con `Esc` o el botón de cerrar y devuelve el foco al visor. Solo las tablas hijas directas del documento salen de la columna de texto (`.table-bleed`, centradas con flex, sin `transform`); las anidadas se desplazan en horizontal. Los botones flotantes de las tablas («Ajustar texto»/«Cortar» y expandir) aparecen al hacer hover, como la barra de los bloques de código; el asa de cada columna es una franja fina en el borde del encabezado con cursor `col-resize`, visible al hacer hover o recibir foco.
- **Confirmaciones destructivas:** en rojo (`--danger`) y cancelables con `Esc` (`app/src/lib/Confirm.svelte`).
- **Editor de notas (`packages/editor` de carpinote):** sus componentes usan tokens `--cn-*` con valores por defecto en el paquete; el panel de capy los mapea a los tokens de la tabla en `.capy-note` (`app/src/theme.css`), así que el tema claro/oscuro de capy se hereda sin tocar el editor. Las barras y diálogos del editor siguen la misma paleta, radios y tipografía.
- **ui-kit de plugins:** `app/src/plugins/kit.css` usa los mismos tokens; barras de progreso de 3 px con extremos redondeados.

## 5. Íconos

- **Interfaz:** [Tabler](third-party.md#7-tabler-icons) (contorno, trazo 1.8), desde un solo catálogo: `app/src/icons/catalog.js`. Se dibujan con `Icon.svelte`, con `svgIcon()` en el DOM hecho sin Svelte y con `glyph()` en los plugins. No se escriben trazos a mano ni se usan caracteres como íconos: lo impiden `catalog.test.js` y `characters.test.js`.
- **Para agregar uno:** se elige en Tabler, se importa su SVG en el catálogo y se le da un nombre según su significado. Dos nombres con el mismo dibujo van en `SAME_DRAWING`, con el motivo. Se mira a 12 y 14 px antes de usarlo.
- **Ícono de un panel:** lo decide `panelIcon` (`app/src/layout/panelIcon.js`), igual en la pestaña, también al arrastrarla, en el encabezado y en la paleta.
- **Logos:** los agentes y los programas usan el de su marca (Material o propio), no Tabler.
- Archivos y carpetas: **Material Icon Theme** con el mismo mapeo que VS Code ([third-party.md §1](third-party.md#1-material-icon-theme)). Resolución en `app/src/icons/`.
- Íconos propios (marcas que el tema no tiene): `app/public/icons/antigravity.svg` y `capynote.svg`.
- Ícono de la app: Asoma (`peek`, por defecto), Onsen y Yuzu en `assets/app-icons/*.svg`, con PNG 32/128/256/512 en `app/src-tauri/icons/app/` generados con `rsvg-convert`. Dentro de la interfaz el logo es solo la cabeza, que se lee mejor a 18 px.
