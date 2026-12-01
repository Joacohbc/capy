# Modelo de dominio

Entidades, máquinas de estado e invariantes. El vocabulario está en [context.md](context.md).

## 1. Espacio de trabajo

Modelo puro en `app/src/layout/model.js` (árbol) y `app/src/layout/workspace.js` (espacios y pestañas). Toda operación devuelve un workspace nuevo; los componentes Svelte nunca mutan el árbol a mano.

```
Workspace { version: 1, spaces[], activeSpace, closedTabs[≤10] }
  └ Space { id, name, cwd, tabs[], activeTab, mru[≤20], explorer[] }
      └ Tab { id, title, tree, focus, zoom, floating… }
          └ Node = split { id, dir: row | column, ratio ∈ [0.1, 0.9], a, b }
                 | panel { id, kind, state }
```

**Invariantes**

- Un espacio siempre tiene al menos una pestaña: si pierde la última, recibe una terminal nueva en su `cwd`.
- Una pestaña siempre tiene al menos un panel fijo: si se vacía, desaparece. Si se cierran todos los paneles fijos, los flotantes vuelven al layout.
- `ratio` siempre está entre `MIN_RATIO` (0.1) y `MAX_RATIO` (0.9).
- **Mover un panel conserva su `id` y su `state`** (`workspace.movePanel`). Así una terminal sigue enganchada a su `sessionId` y un editor a su buffer. Nunca recrear un panel para moverlo.
- Auto-tiling: `autoDir(rect)` → `row` si `w >= h`, si no `column`. Una dirección explícita lo reemplaza.
- Cerrar una pestaña la guarda en `closedTabs` (máximo 10) para `Ctrl+Shift+T`.
- `sanitize()` valida el JSON restaurado: un nodo inválido se descarta en vez de romper el arranque.
- El workspace se guarda como `workspace.json` en el estado ([architecture.md §3](architecture.md#3-persistencia-y-configuración)), con debounce de 400 ms.

**Tipos de panel (`kind`)**: `terminal { cwd, sessionId }`, `editor { path, … }`, `diff`, `settings`, y los visores `image`, `pdf`, `csv`, `markdown`, `note`, que elige `viewerFor(path)` (`app/src/viewers/kinds.js`) según la extensión. Lo que no tiene visor va al editor.

**Restaurar una terminal:** el panel guarda `sessionId`. Al reabrir, la UI pide `Attach`; si la sesión ya no existe en `capyd`, el panel ofrece reabrir una terminal en su `cwd`.

## 2. Buffer del editor

```mermaid
stateDiagram-v2
  [*] --> Limpio: abrir (lee mtime + hash)
  Limpio --> Modificado: editar
  Modificado --> Limpio: guardar (versión esperada OK) / descartar
  Modificado --> Conflicto: guardar y el disco cambió
  Conflicto --> Limpio: sobrescribir / recargar
  Limpio --> Hibernado: oculto > 45 s
  Hibernado --> Limpio: volver a mostrarse
  Limpio --> Limpio: cambio externo → recarga en silencio
  Modificado --> Modificado: cambio externo → aviso en la barra
```

**Invariantes**

- **Guardar con versión esperada:** escribir solo si `mtime + hash` no cambiaron desde que se leyó. Nunca pisar un cambio externo sin que el usuario lo elija.
- **Un buffer modificado nunca hiberna** ni se descarta sin confirmación.
- Mientras está modificado se respalda en `backups/` (hot exit); el respaldo se borra al guardar o descartar.
- Límites: más de 2 MB sin resaltado; más de 20 MB solo lectura; más de 100 MB se rechaza y se ofrece `less` en una terminal.
- Abrir un archivo reutiliza un editor sin cambios de la pestaña; si no hay, abre un split.

## 3. Estado de un agente

`Tracker` en `crates/capyd/src/agents.rs` (puro, con tests). Se evalúa cada 1 s por sesión viva.

```mermaid
stateDiagram-v2
  [*] --> Idle: agente detectado en primer plano
  Idle --> Working: salida en los últimos 3 s (sin contar el eco de 250 ms tras una tecla)
  Working --> Done: silencio y el usuario le había dado una tarea
  Working --> Idle: silencio sin tarea
  Idle --> Waiting: campana, OSC 9/777 o un prompt suyo en pantalla
  Working --> Waiting: campana, OSC 9/777 o prompt
  Waiting --> Idle: el usuario escribe
  Done --> Idle: el usuario escribe
```

**Reglas**

- `Waiting` tiene prioridad sobre `Working`: una señal o un prompt visible gana aunque haya salida.
- Si el agente sale del primer plano, cambia por otro o la sesión termina, se olvida todo (`forget`): vuelve a `Idle` sin agente.
- La UI (`app/src/agents/agents.js`) manda una notificación de escritorio cuando un agente pasa a `waiting` o `done` y su panel no está a la vista (o la ventana no tiene foco). Máximo una cada 30 s por agente (`NOTIFY_INTERVAL_MS`).

## 4. Git

Lógica en `crates/capy-core/src/git.rs`, siempre con el CLI de `git` (D11) y `--porcelain=v2 -z`.

- Secciones `Merge`, `Staged` y `Changes` (`app/src/git/model.js`).
- Stage, unstage y revertir por bloque se aplican con `git apply --cached --unidiff-zero`.
- **Acciones destructivas con confirmación en rojo** (cancelable con `Esc`): descartar, borrar sin versionar (va a la papelera), revertir un bloque, borrar un stash, limpiar stashes y amend de un HEAD ya publicado (`git_head_pushed`).
- Historial de a 300 commits (`LOG_PAGE`), máximo 3000.
- PRs solo con `gh`; sin `gh`, la pestaña muestra `no gh`.

## 5. Archivos del espacio

- Crear acepta rutas intermedias (`a/b/c.txt`). Borrar manda a la papelera (`trash`), nunca `rm`.
- El explorador lista hasta 5000 entradas por carpeta; `.git` siempre oculto.
- Índice difuso: hasta 200 000 rutas, 200 resultados, respeta `.gitignore`, se invalida a los 20 s o por cambios.
- Búsqueda: hasta 5000 coincidencias (200 por archivo); omite binarios y archivos de más de 20 MB; cancelable.
