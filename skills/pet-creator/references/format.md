# capy pet format

Source of truth in capy: `app/src/pets/spec.js` (validation), `app/src/pets/behavior.js` (states) and `.docs/plugins.md`.

## plugin.json

```json
{
  "id": "my-pets",
  "name": "My pets",
  "version": "1.0.0",
  "permissions": [],
  "contributes": {
    "pets": [
      {
        "id": "cat",
        "name": "Cat",
        "sprite": "cat.svg",
        "frame": [32, 24],
        "scale": 2,
        "speed": 24,
        "animations": {
          "idle": [
            { "row": 0, "frames": 16, "fps": 10, "weight": 4 },
            { "row": 1, "frames": 12, "fps": 12, "loop": false },
            { "row": 2, "frames": 16, "fps": 12, "loop": false }
          ],
          "walk": [
            { "row": 3, "frames": 8, "fps": 12, "weight": 3 },
            { "row": 4, "frames": 8, "fps": 18, "speed": 2 }
          ],
          "sit":   { "row": 5, "frames": 16, "fps": 8 },
          "sleep": { "row": 6, "frames": 16, "fps": 6 },
          "drag":  { "row": 7, "frames": 8, "fps": 14 },
          "fall":  { "row": 8, "frames": 4, "fps": 14 },
          "land":  { "row": 9, "frames": 6, "fps": 20, "loop": false }
        }
      }
    ]
  }
}
```

A pet drawn with live SVGs has no `sprite`; each variant names its own file (this is how capy's built-in pets are made):

```json
{
  "id": "frog",
  "name": { "es": "Rana", "en": "Frog" },
  "frame": [40, 36],
  "scale": 1,
  "speed": 20,
  "animations": {
    "idle": [
      { "svg": "frog/idle.svg", "duration": 3.0, "weight": 5 },
      { "svg": "frog/look.svg", "duration": 2.6, "loop": false, "weight": 2 }
    ],
    "walk": [
      { "svg": "frog/walk.svg", "duration": 0.6, "weight": 3 },
      { "svg": "frog/trot.svg", "duration": 0.42, "speed": 2.2 }
    ],
    "land": { "svg": "frog/land.svg", "duration": 0.35, "loop": false }
  }
}
```

One plugin can contribute several pets. Each pet shows up in the picker as `name`, and its kind is `<plugin-id>/<pet-id>`.

## Fields and limits

| Field | Rule | Default |
| --- | --- | --- |
| `id` | `[a-z0-9-]{1,64}` | required |
| `name` | Text, trimmed to 40 characters | the `id` |
| `sprite` | Relative path to a `.png` or `.svg` inside the plugin folder: no `..`, no leading `/`, no URL; segments use `[A-Za-z0-9._-]` | required by sheet-row variants; without it they are ignored |
| `frame` | `[width, height]` in sheet pixels, integers from 8 to 128 | required |
| `scale` | 1–4: on-screen size = frame × scale. The sheet is drawn at its final size, so an SVG stays crisp at any scale | 2 |
| `speed` | Walking speed in screen px/s, 5–80 | 24 |
| `animations.<name>` | One variant, or a list of up to 8 variants that capy picks at random | — |
| variant `svg` | Live SVG: relative path to a `.svg` inside the plugin folder, same path rules as `sprite`. Replaces `row`, `frames` and `fps` | — |
| variant `duration` | Live SVG: seconds the animation lasts, 0.1–30 (clamped). A `"loop": false` variant ends its state after it | 1 |
| variant `row` | Row of the sheet (0 = top), integer 0–63 | required (sheet) |
| variant `frames` | Frames in that row from the left, 1–16 | required (sheet) |
| variant `fps` | 1–24 (out-of-range values are clamped) | 4 |
| variant `weight` | Relative chance among the variants, 0.01–100 | 1 |
| variant `loop` | `false`: play once, then the state ends (a yawn, a shake, a landing) | `true` |
| variant `speed` | Walking speed multiplier for `walk` variants (a trot), 0.25–4 | 1 |

An invalid variant is dropped, and an animation without a valid variant falls back to `idle`. A pet without a valid `idle` is skipped.

## Live SVGs

- One file per variant, animated by CSS `@keyframes` inside a `<style>` in the SVG. capy shows it as an `<img>` filling `frame × scale`, so no script runs and nothing external loads.
- Each entry into a state loads the file again, which restarts its animation (even when the same file plays twice in a row). Make loops seamless over `duration`.
- Animate in **steps**, like a sprite: sampled keyframes with `steps(1, end)` (or `steps(n, end)` between a few keyframes). WebKit repaints an image whose animation eases continuously on every display frame, which costs about three times the CPU of a sprite sheet; stepped, a dozen pets stay close to sheets.
- Give the root `width`/`height` equal to `frame` and use `"scale": 1`, so capy shows it 1:1.
- Self-contained: no `<script>`, no `on…=` attributes, no `href`/`src`/`url()` pointing anywhere but `#id`, no `@import`. `validate.mjs` rejects files that break this and files that do not exist.
- Add `@media (prefers-reduced-motion: reduce) { * { animation: none !important; } }` and put each moving part's first pose in its `transform` attribute, so a still pet stands in place.
- Put limbs **behind** the body and let their rounded tops reach into it: a limb drawn over the body shows its top as a seam, which gets obvious when the user enlarges pets (`pets.size`). Shade the far limbs darker so the sides still read.
- `examples/rig.py` writes files that follow all of this from a rig and pose functions.

## Sheet layout

- Cell `(col, row)` is at `x = col × frame.w`, `y = row × frame.h`.
- The sheet must be at least `max(frames) × w` wide and `(max(row) + 1) × h` tall.
- The art faces **right**. Walking left mirrors it horizontally.
- The feet touch the **bottom edge** of the cell, since that line rests on the floor.
- Transparent background.
- Keep every shape inside its cell. Anything that crosses the edge shows up in the neighboring frame. In an SVG sheet, also clip each frame to its cell (`<clipPath id="cell"><rect width="W" height="H"/></clipPath>` and `clip-path="url(#cell)"` on each frame group), so a pose that pokes out (a lowered snout) is cut instead of bleeding.
- capy draws pets over terminals and code, under a soft floor shadow. Pick fills that contrast with dark and light backgrounds (the built-in black cat is charcoal, not black); an outline is optional.

## Animations (states)

| State | When | Suggested art |
| --- | --- | --- |
| `idle` | Standing, 1.5–4 s, or as long as a non-looping variant lasts. Idle can follow idle, so variants mix | A breathing loop (with a blink) as the heavy-weight base, plus one-shot variants: look around, sniff, yawn, shake |
| `walk` | Walking along a floor, 2–7 s, turning around at the edges | 8-frame leg cycle with a small body bob; a faster `speed` variant for a trot |
| `sit` | Resting 3–8 s. It is also the only state when the system asks for reduced motion | Sitting and breathing; an accessory variant is a nice touch |
| `sleep` | After sitting, 8–20 s | Lying down, eyes closed, slow breathing, rising «z» |
| `drag` | While the user holds it. capy swings the whole sprite like a pendulum and speeds up the frames with the pointer speed | Legs paddling, eyes wide |
| `fall` | Dropped, thrown, after a hop, or when its floor vanished | Legs spread, eyes wide |
| `land` | Right after touching the floor (`loop: false`) | Squash and recover, 4–6 frames |
| `climb` | A hop up or down a one-tile step (`loop: false`, ~0.28 s) | Crouch, push off, tuck, touch down, 4–6 frames. Missing: the walk cycle |
| `fly` | Only with `"flies": true`: flying between floors | Wings flapping (and a glide variant), legs tucked, 6–8 frames |
| `peek` | At an edge with a drop ahead (`loop: false`) | Lean over and look down, then lean back, 12–16 frames |
| `eat` | Standing next to a food tile, snout over it (2.5–4 s) | Head down, chewing, 8–12 frames. The snout should sit about 0.42 × frame width ahead of the center |
| `swim` | On water: swimmers (`"swims": true`) go in; others swim to the shore if they fall in. Missing: the walk cycle | Paddling, head up. capy clips the bottom 40 % of the frame (under the waterline), so keep the head and back above it, 8 frames |
| `curl` | Curled up on a resting tile (`rest`), 10–30 s. Missing: `sleep` | Curled into a ball, slow breathing, 12–16 frames |
| `pet` | Being petted (petting mode), at least 2 s. Missing: `sit` | Eyes closed, leaning into the hand, a little wiggle, 8–12 frames |

Smooth motion comes from frames, not from capy:
- Sample a pose function over time (`sin` for breathing and leg cycles, an ease-in-out envelope for one-shots).
- Do not hand-place 2 frames: a 16-frame loop at 8–12 fps reads as fluid.
- capy moves pets at up to 30 fps, so an `fps` above 24 would add nothing anyway.

## Tilesets

```json
"contributes": {
  "tiles": [{
    "id": "meadow", "name": "Meadow", "sprite": "tiles.svg", "size": 16,
    "tiles": [
      { "id": "grass", "name": "Grass", "col": 0, "row": 0, "under": "dirt" },
      { "id": "dirt", "name": "Dirt", "col": 1, "row": 0 },
      { "id": "flower", "name": "Flower", "col": 2, "row": 0, "solid": false }
    ]
  }]
}
```

| Field | Rule | Default |
| --- | --- | --- |
| `id` | `[a-z0-9-]{1,64}`; tile kinds are `<plugin>/<set>/<tile>` | required |
| `sprite` | Relative `.png` / `.svg` inside the plugin folder | required |
| `size` | Cell size in sheet pixels, 8–64. Always drawn at 16 screen px | required |
| `tiles[].id` | `[a-z0-9-]{1,64}`, unique in the set | required |
| `tiles[].col`, `row` | Cell of the sheet, integers 0–63 | required |
| `tiles[].solid` | `false` makes it decoration (not walkable) | `true` |
| `tiles[].food` | `true` makes it food: not walkable; pets walk to it, play `eat` and it disappears. Draw it at the bottom of the cell | `false` |
| `tiles[].liquid` | `true` makes it water: not walkable; the surface of each run is a floor only swimmers go into. Draw the waterline near the cell top | `false` |
| `tiles[].rest` | `true` makes it a resting spot (cushion, basket): not walkable; pets walk to it and play `curl` on it | `false` |
| `tiles[].under` | Id of a tile in the same set, drawn instead when a solid tile sits on top (for water: when more water sits on top) | — |

At most 64 tiles per set. Solid tiles are one-way platforms: pets walk on the top face of each horizontal run and pass through from below or the sides.

## Flying pets

`"flies": true` on a pet makes it take off now and then (`fly`), fly through a few points in the air and land on another floor (a platform, a panel or the window floor). Give it a `fly` animation; the validator warns when it is missing. Keep raised wings inside the cell: frames are clipped.

## Swimming pets

`"swims": true` makes a pet walk into water tiles (`liquid`) and swim (`swim`); pets without it keep out of the water and, if they fall in, swim to the shore and climb out. capy draws a swimming pet 40 % of its height lower and clips it at the waterline, so draw `swim` with the head and back in the top 60 % of the frame. Without a `swim` animation it paddles with the walk cycle.

## Structures

```json
"contributes": {
  "structures": [{ "id": "house", "name": "House", "tiles": [[3, 0, "meadow/wood"], [0, 5, "meadow/grass"]] }]
}
```

Prebuilt builds the user places from the «Estructuras» menu in build mode. `tiles` are `[col, row, kind]` from the top-left; `kind` is `<tileset>/<tile>` of the same plugin (or a full `<plugin>/<tileset>/<tile>`). Up to 128 × 128 cells and 2000 tiles. `examples/tiles.py` writes them from text maps (one character per cell), which is the easiest way to draw them.

## Diets and food categories

A food tile may name a category: `"food": "fish"` (`[a-z0-9-]`); `"food": true` is food for every pet. A pet's `"diet": ["fish", "milk"]` lists the categories it eats; a pet without `diet` eats anything. capy's set uses `plant` (capybara, rabbit, snail), `fish`, `meat`, `milk` (cats), `meat` (dog), `fish` (penguin), `bug` (frog), `meat`, `bug` (fox), `bug`, `seed` (tero) and `plant`, `seed`, `bug` (duckling).

## Localized names

Any `name` (pet, tileset, tile, structure) may be `{ "es": "Gato negro", "en": "Black cat" }`; capy picks the UI language, then Spanish, then any.

## Checking that frames stay in their cell

capy clips each pet to its frame, so a pose that pokes out shows as a cut ear or tail. Render a sheet (`rsvg-convert -z 4`) and look for cut shapes; open a live SVG in a browser and watch every state play, since its `viewBox` is the frame.
