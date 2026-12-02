#!/usr/bin/env python3
"""Writes capy's built-in pets plugin: every pet as live SVGs, the «Pradera» tileset, the prebuilt
structures and plugin.json.

    python3 skills/pet-creator/examples/pets.py [dest]      # default: plugins/pets

The pets come from rig.py (the engine) and three species modules: four_legs.py (capybara, cats,
dog, fox, rabbit), birds.py (tero, duckling, penguin) and critters.py (frog, snail).
"""
import json
import sys
from pathlib import Path

import birds
import critters
import four_legs
import tiles

ORDER = [(four_legs, "capybara"), (four_legs, "cat-orange"), (four_legs, "cat-black"), (four_legs, "cat-cow"), (four_legs, "dog"), (four_legs, "fox"),
         (four_legs, "rabbit"), (birds, "tero"), (birds, "duck"), (birds, "penguin"), (critters, "frog"), (critters, "snail")]


def main():
    dest = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[3] / "plugins/pets")
    dest.mkdir(parents=True, exist_ok=True)
    # Sprite sheets from before the live pets; the folders are rewritten below.
    for old in dest.glob("*.svg"):
        if old.name != "tiles.svg":
            old.unlink()
    pets = [module.build(dest, key) for module, key in ORDER]
    tiles.write(dest)
    manifest = {
        "id": "pets", "name": "Pets", "version": "3.0.0", "permissions": [],
        "contributes": {"pets": pets, "tiles": [tiles.tileset()], "structures": tiles.structures()},
    }
    (dest / "plugin.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"wrote {dest / 'plugin.json'}")


if __name__ == "__main__":
    main()
