---
name: pet-creator
description: Create or adapt an animated desktop pet, or a tileset for pets to walk on, for capy and package it as a capy plugin (plugin.json + live SVGs or sprite sheets in ~/.config/capy/plugins/<id>/). Use when the user wants a new pet (capybara, cat, dragon, their own character…), wants to turn their own images, frames or GIF into a capy pet, or wants to fix a pet that does not show up or animates wrong.
---

# pet-creator

capy draws pets that wander over its panels. A pet is **data, not code**: a plugin folder with a `plugin.json` that declares `contributes.pets` and the art. No `index.js` is needed. Each animation variant is drawn one of two ways:

- **Live SVG** (`"svg"`, `"duration"`): one `.svg` per variant, animated by CSS `@keyframes` inside the file. capy shows it as an `<img>`, so no script runs and nothing external loads; each entry into a state reloads the file and restarts it. Animate in steps (see references/format.md) to keep CPU low. capy's built-in pets are all live SVGs.
- **Sprite-sheet row** (`"row"`, `"frames"`, `"fps"`): one PNG or SVG sheet (`"sprite"`), one row per variant, frames left to right. Best for existing frames or a GIF.

```
~/.config/capy/plugins/<plugin-id>/
├── plugin.json      # manifest with contributes.pets
├── <pet>/<state>.svg  # live SVGs, one per variant (or:)
├── <pet>.svg|png    # sprite sheet: one row per animation, frames left to right
└── LICENSE          # only when the art comes from someone else
```

The full format, limits and animation semantics are in [references/format.md](references/format.md). Read it before writing a manifest.

## Workflow

1. **Ask what the user wants** when the request leaves it open:
   - The character, and whether there is source art (their own drawing, frames, a GIF, a sprite sheet). If there is none, draw an original one (step 3a).
   - The plugin id (`[a-z0-9-]`, it must equal the folder name), plus the pet id and display name.
   - Size on screen. Live SVGs use `"scale": 1` with `frame` equal to the SVG's `width`/`height` (the built-in cats are 62×55); a sheet defaults to scale 2.
2. **Check the art's origin.** Use only art the user made, art with a license that allows it (record it in `LICENSE` and the plugin's `README`), or art you draw now. Do not recreate characters, sprites or mascots from existing games, films or brands, even renamed.
3. **Make the art.** It faces **right** (capy mirrors it to walk left), and the feet touch the **bottom edge** of each frame.
   - **a. Draw it (live SVGs).** Start from capy's own generators in [examples/](examples/): [rig.py](examples/rig.py) is the engine and [four_legs.py](examples/four_legs.py) (cats, dog, fox, rabbit, capybara), [birds.py](examples/birds.py) (duckling) and [critters.py](examples/critters.py) (frog, snail) are species modules; [pets.py](examples/pets.py) writes them all plus `plugin.json`. Copy `examples/` to a working folder of the user and work there, never in this skill's folder: installed with capy, it is replaced whole by every update. Start from the closest species and change its shapes, palette and poses. The technique:
     - **Rig.** The pet is drawn once as nested groups, one per moving part (tail, legs, body, head, ears, eyes, mouth), around a ground point under its feet.
     - **Pose functions.** A pose maps each part to a few numbers (position, rotation, scale); a pose function gives the pose at time `t`. `rig.svg()` samples it into one `@keyframes` per moving part, with the same transform functions in every keyframe, and plays them in steps (`steps(1, end)`) like a sprite: a continuously eased animation repaints on every display frame and costs about three times the CPU.
     - **Still frame.** Each part also carries its first pose as its `transform` attribute, and `@media (prefers-reduced-motion: reduce)` stops every animation, so a still pet still stands in place.
     - **Limbs.** Every leg sits behind the body, which hides its rounded top (a leg drawn over the body shows a seam that grows with `pets.size`); far legs are a darker shade. Shoulder and haunch ellipses under the body's rounded ends keep end legs attached when they swing. Only when lying (`sleep`, `curl`) do the near legs go in front as tucked paws (the `legs_front` look flag in `four_legs.py`).
     - **Face.** The `mouth` part scales about its own centre on each muzzle (`MOUTH_AT`), so it opens under the nose instead of sliding. Blush sits per muzzle (`CHEEKS`) clear of the nose, mouth and whiskers; among the built-in pets only the cats, rabbit, frog and snail have it.
     - **Output.** `rig.build()` writes `<pet>/<state>.svg` per variant and returns the `contributes.pets` entry with `svg`, `duration`, `loop`, `weight` and `speed`.
     - **Style.** Flat geometric kawaii: profile facing right with the head turned three-quarters toward the viewer, rounded shapes, no outlines, a few shades per color, round ink strokes and, on some species, blush. Match it unless the user asks for another one.
     - **Self-contained.** No `<script>`, no `on…=` handlers, no external `href`/`src`/`url()`/`@import` (only `#id` references): `validate.mjs` rejects them.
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
   - A live SVG variant's `duration` (0.1–30 s) is its loop length; a `"loop": false` variant ends its state after `duration`.
   - In a sheet, use 8–16 frames per loop at 8–12 fps (up to 24), not 2 frames at 1 fps.
5. **Validate.**
   ```bash
   node scripts/validate.mjs ~/.config/capy/plugins/<plugin-id>
   ```
   It applies the same rules as capy (`app/src/pets/spec.js`):
   - `sprite` and `svg` paths inside the folder (`svg` ends in `.svg`);
   - frame size 8–128 px;
   - at most 16 frames and 8 variants per animation;
   - fps 1–24;
   - live SVG `duration` 0.1–30 s;
   - scale 1–4;
   - speed 5–80.

   It also checks that every sheet variant fits inside the sheet, and that every live SVG exists and has no script or external reference. Fix every error, because capy skips an invalid pet and shows a notice.
6. **Preview** (optional, useful for drawn art). Open each live SVG in a browser to watch it play. Render a sheet at 6× (`rsvg-convert -z 6 pet.svg -o /tmp/pet.png` or any browser) and check for clipped shapes, frames that jitter between columns, and feet that do not sit on the bottom edge.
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

- [examples/four_legs.py](examples/four_legs.py): one rig and one set of poses fitted to seven bodies; the three cats differ only in palette and markings, and the rabbit hops instead of walking.
- [examples/birds.py](examples/birds.py): the duckling swims (`"swims": true`); a species with `flies=True` also gets `fly` and `glide` animations (`"flies": true`).
- [examples/critters.py](examples/critters.py): a frog that hops and catches food with its tongue, and a snail that hides in its shell.

## Adapting a built-in pet

To change one of capy's pets, copy `examples/` to a working folder (an update of capy replaces this skill's folder whole), edit the species module there and run `python3 pets.py <dest>` in it, or copy `plugins/pets/` from the repo to `~/.config/capy/plugins/pets/` and edit it. A user plugin with the same id replaces the built-in one. To keep both, give the copy another plugin id (folder name and `id`).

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
| A live SVG is rejected | It has a `<script>`, an `on…=` handler or an external `href`/`src`/`url()`/`@import`. Keep only `#id` references. |
| A live SVG stands still | The system asks for reduced motion (by design), or its CSS has no `@keyframes` running on the parts. |
| Hard to see over text | The colors are too close to the background; use a darker shade for legs and the far side, or add a soft outline. |
