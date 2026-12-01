---
name: pet-creator
description: Create or adapt an animated desktop pet, or a tileset for pets to walk on, for capy and package it as a capy plugin (plugin.json + sprite sheets in ~/.config/capy/plugins/<id>/). Use when the user wants a new pet (capybara, cat, dragon, their own character…), wants to turn their own images, frames or GIF into a capy pet, or wants to fix a pet that does not show up or animates wrong.
---

# pet-creator

capy draws pets that wander over its panels. A pet is **data, not code**: a plugin folder with a `plugin.json` that declares `contributes.pets` and a sprite sheet (PNG or SVG). No `index.js` is needed.

```
~/.config/capy/plugins/<plugin-id>/
├── plugin.json      # manifest with contributes.pets
├── <pet>.svg|png    # sprite sheet: one row per animation, frames left to right
└── LICENSE          # only when the art comes from someone else
```

The full format, limits and animation semantics are in [references/format.md](references/format.md). Read it before writing a manifest.

## Workflow

1. **Ask what the user wants** when the request leaves it open:
   - The character, and whether there is source art (their own drawing, frames, a GIF, a sprite sheet). If there is none, draw an original one (step 3a).
   - The plugin id (`[a-z0-9-]`, it must equal the folder name), plus the pet id and display name.
   - Size on screen. The default is a 32×24 frame at scale 2.
2. **Check the art's origin.** Use only art the user made, art with a license that allows it (record it in `LICENSE` and the plugin's `README`), or art you draw now. Do not recreate characters, sprites or mascots from existing games, films or brands, even renamed.
3. **Make the sprite sheet.** It faces **right** (capy mirrors it to walk left), and the feet touch the **bottom edge** of each frame.
   - **a. Draw it (SVG).** Copy [examples/capybara.py](examples/capybara.py), the generator of capy's own capybara, and change the shapes and colors. It shows the technique:
     - **Pose function.** One `pose(params)` function builds a frame from reusable parts (body, head, ears, legs, eyes, mouth), and each animation samples it over time, which is what makes frames fluid.
     - **Logo style.** capy's capybara reuses the head of the logo (`assets/capy.svg`): flat geometric shapes, no outlines, a few shades of one color, a dot eye. Match that style unless the user asks for another one.
     - **Output.** It writes both the sheet and `plugin.json`, with variants, weights and one-shots.
     - **Style.** Use flat shapes with 4–8 colors and keep every shape, including its outline, inside its cell.
   - **b. Adapt existing frames.** Get one image per frame, all the same size (split a GIF with `magick in.gif -coalesce frame_%02d.png` if ImageMagick is installed). Then assemble them with `scripts/compose.mjs`, which writes an SVG sheet and prints the `animations` block:
     ```bash
     node scripts/compose.mjs --frame 32x32 --out ~/.config/capy/plugins/my-pets/cat.svg \
       idle=idle1.png,idle2.png walk=w1.png,w2.png,w3.png,w4.png sleep=z1.png,z2.png
     ```
   - **c. Adapt an existing sheet.** Measure the frame size and map each row to an animation. If the rows are in a different order or face left, re-compose them with `compose.mjs` (extract the frames first) instead of editing pixels by hand.
4. **Write `plugin.json`** using the template in [references/format.md](references/format.md).
   - `idle` is required; any missing animation falls back to `idle`.
   - Full set: `idle`, `walk`, `sit`, `sleep`, `drag` (legs paddling), `fall`, `land` (squash), `eat` (head down, chewing) and `peek` (leaning over an edge to look down).
   - Give `idle` several **variants**: a weighted breathing loop plus one-shot (`"loop": false`) variants such as look around, sniff, yawn or shake.
   - `walk` can have a faster trot variant (`"speed": 2`).
   - Use 8–16 frames per loop at 8–12 fps (up to 24), not 2 frames at 1 fps.
5. **Validate.**
   ```bash
   node scripts/validate.mjs ~/.config/capy/plugins/<plugin-id>
   ```
   It applies the same rules as capy (`app/src/pets/spec.js`):
   - sprite path inside the folder;
   - frame size 8–128 px;
   - at most 16 frames and 8 variants per animation;
   - fps 1–24;
   - scale 1–4;
   - speed 5–80.

   It also checks that every variant fits inside the sheet. Fix every error, because capy skips an invalid pet and shows a notice.
6. **Preview** (optional, useful for drawn art). Render the sheet at 6× and look at it. With `rsvg-convert -z 6 pet.svg -o /tmp/pet.png` or any browser, check for clipped shapes, frames that jitter between columns, and feet that do not sit on the bottom edge.
7. **Try it in capy.**
   - Restart capy: plugins load at startup, and terminals survive the restart.
   - Run **«Mascotas: agregar…»** (Pets: add…) from the palette (`Ctrl+Shift+P`) and pick the pet.
   - Drag it side to side, throw it and click it, to check `drag`, `fall` and `land`.
   - Enabling pets also turns on `pets.enabled` in `settings.json`.

## Tilesets (things pets walk on)

In build mode («Mascotas: construir (tiles)») the user paints tiles on a 16 px grid, and pets walk on the solid ones.

A plugin adds tiles with `contributes.tiles`: a sprite sheet of square cells plus a list of tiles. The format is in [references/format.md](references/format.md#tilesets).
- **Solid tiles:** one-way platforms. Draw them edge to edge so runs tile without seams, and put the walkable surface at the top of the cell, since pets stand on the cell's top edge.
- **Decorations:** `"solid": false` (flowers, signs). Keep them flat, like the solid tiles.
- **Food:** `"food": true`. Pets walk to it, play their `eat` animation and the tile disappears; draw it resting on the bottom of the cell.
- **`under`:** the look a tile takes when a solid tile sits on top of it, so a grass column shows dirt below its top.

[examples/tiles.py](examples/tiles.py) generates capy's «Pradera» set and its prebuilt structures (text maps); copy it as a starting point. `validate.mjs` checks tilesets and structures too.

## More examples

- [examples/cat.py](examples/cat.py): one animal in several coats (black, orange, cow) reusing the capybara's poses: only the drawing changes.
- [examples/tero.py](examples/tero.py): a bird with its own anatomy and poses that flies (`"flies": true`, `fly` animation).

## Adapting a built-in pet

To change capy's capybara, copy `plugins/pets/` from the repo to `~/.config/capy/plugins/pets/` and edit it. A user plugin with the same id replaces the built-in one. To keep both, give the copy another plugin id (folder name and `id`).

## Troubleshooting

| Symptom | Cause |
| --- | --- |
| The pet is not in the picker | The folder name differs from `id`, `plugin.json` is invalid JSON, the plugin is in `plugins.disabled`, or capy was not restarted. Run `validate.mjs`. |
| Notice «mascota inválida» | An entry fails validation (see `validate.mjs` output). |
| Frames bleed into each other | `frame` does not match the real cell size, or a shape crosses a cell edge. |
| It floats above the floor | Empty rows at the bottom of each frame: crop them or draw the feet on the bottom edge. |
| It moonwalks | The art faces left; capy expects it to face right. |
| Blurry PNG | That is expected only with a non-integer `scale`; use 1, 2, 3 or 4, or switch to SVG. |
| Choppy animation | Too few frames: sample a pose function into 8–16 frames per loop. |
| Hard to see over text | The colors are too close to the background; use a darker shade for legs and the far side, or add a soft outline. |
