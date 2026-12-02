#!/usr/bin/env python3
"""Generates the built-in tileset (plugins/pets/tiles.svg) that pets walk on.

16×16 tiles in the flat style of capy's logo (no outlines), like the capybara. Solid tiles are
drawn edge to edge so runs tile seamlessly; decorations (`"solid": false`) and food
(`"food": true`, eaten by pets) stand alone. `under` is the tile drawn instead when a solid tile sits on top (grass → dirt).

Used by capybara.py, which writes plugin.json; it can also run alone to rewrite the SVG.
"""
import sys
from pathlib import Path

S = 16

DIRT, DIRT_DARK, PEBBLE = "#b9824f", "#9c6a3e", "#d6a777"
GRASS, GRASS_LIGHT, GRASS_DARK = "#7cc65a", "#a5df7f", "#58a13c"
WOOD, WOOD_LIGHT, WOOD_DARK = "#dca064", "#efc08a", "#a96f3c"
STONE, STONE_LIGHT, STONE_DARK = "#a3acb8", "#c9d0d9", "#7b8592"
BRICK, BRICK_LIGHT, MORTAR = "#d9715a", "#ef977f", "#f1d3b8"
CLOUD, CLOUD_SHADE = "#fbfcff", "#d9e2f5"
LEAVES, LEAVES_LIGHT, LEAVES_DARK = "#5fb24a", "#8ad36b", "#3f8a33"
TRUNK, TRUNK_DARK = "#9a6640", "#74492b"
PINK, PINK_LIGHT, YELLOW, STEM = "#f58fb0", "#ffc2d6", "#ffd75e", "#5da544"
RED, WHITE, YUZU, LEAF = "#e9564f", "#ffffff", "#ffbf47", "#79c25a"


def dirt():
    return (f'<rect width="16" height="16" fill="{DIRT}"/>'
            f'<rect y="13" width="16" height="3" fill="{DIRT_DARK}" opacity=".5"/>'
            f'<circle cx="4" cy="6" r="1.1" fill="{PEBBLE}"/><circle cx="11" cy="10" r="1.3" fill="{PEBBLE}"/><circle cx="8" cy="3" r=".7" fill="{DIRT_DARK}"/><circle cx="13" cy="4" r=".8" fill="{DIRT_DARK}"/>')


def grass():
    scallop = "M0 6.5" + "".join(f"q2 2.2 4 0" for _ in range(4)) + "V0H0Z"
    return (dirt()
            + f'<path d="{scallop}" fill="{GRASS}"/>'
            + f'<rect width="16" height="2.2" fill="{GRASS_LIGHT}"/>'
            + f'<path d="M3 4.6l.6 -1.6M8.5 5l.5 -1.4M13 4.4l.6 -1.5" stroke="{GRASS_DARK}" stroke-width=".7" stroke-linecap="round"/>')


def wood():
    return (f'<rect width="16" height="16" fill="{WOOD}"/>'
            f'<path d="M0 5.3H16M0 10.6H16" stroke="{WOOD_DARK}" stroke-width=".8"/>'
            f'<path d="M0 1.2H16" stroke="{WOOD_LIGHT}" stroke-width="1.2"/>'
            f'<path d="M5 5.3V10.6M11 0V5.3M12 10.6V16" stroke="{WOOD_DARK}" stroke-width=".6"/>'
            f'<circle cx="2.5" cy="3" r=".5" fill="{WOOD_DARK}"/><circle cx="13.5" cy="8" r=".5" fill="{WOOD_DARK}"/>')


def stone():
    return (f'<rect x=".5" y=".5" width="15" height="15" rx="3" fill="{STONE}"/>'
            f'<path d="M3 3.2q4 -1.2 9 0" stroke="{STONE_LIGHT}" stroke-width="1.2" fill="none" stroke-linecap="round"/>'
            f'<path d="M9 8l1.5 1.5l-1 1.8" stroke="{STONE_DARK}" stroke-width=".7" fill="none" stroke-linecap="round"/>'
            f'<circle cx="4.5" cy="11" r=".9" fill="{STONE_DARK}" opacity=".6"/>')


def brick():
    return (f'<rect width="16" height="16" fill="{MORTAR}"/>'
            f'<rect x=".5" y=".5" width="9" height="7" rx="1" fill="{BRICK}"/><rect x="10.5" y=".5" width="5" height="7" rx="1" fill="{BRICK}"/>'
            f'<rect x=".5" y="8.5" width="4" height="7" rx="1" fill="{BRICK}"/><rect x="5.5" y="8.5" width="10" height="7" rx="1" fill="{BRICK}"/>'
            f'<path d="M1.5 1.8H8.5M11.5 1.8H14.5M6.5 9.8H14.5" stroke="{BRICK_LIGHT}" stroke-width=".9" stroke-linecap="round"/>'
            f'<path d="M0 .3H16"/>')


def bridge():
    return (f'<rect y="1" width="16" height="5" rx="1" fill="{WOOD}"/>'
            f'<path d="M5.3 1.5V5.5M10.6 1.5V5.5" stroke="{WOOD_DARK}" stroke-width=".7"/>'
            f'<path d="M1 2.4H15" stroke="{WOOD_LIGHT}" stroke-width=".8"/>'
            f'<path d="M2 6V9M14 6V9" stroke="{TRUNK_DARK}" stroke-width=".8"/><path d="M0 9.5q8 3 16 0" stroke="{TRUNK}" stroke-width=".7" fill="none"/>')


def cloud():
    # Raised so its top sits near the cell top, where pets stand.
    return (f'<g transform="translate(0 -3.6)"><path d="M1 13.5h14a2.5 2.5 0 0 0 0-5a3.5 3.5 0 0 0 -5.5 -3a4 4 0 0 0 -7 2.5a2.8 2.8 0 0 0 -1.5 5.5z" fill="{CLOUD}"/>'
            f'<path d="M3 12.3h10" stroke="{CLOUD_SHADE}" stroke-width="1.4" stroke-linecap="round"/></g>')


def leaves():
    return (f'<rect width="16" height="16" rx="5" fill="{LEAVES}"/>'
            f'<circle cx="5" cy="5" r="2.6" fill="{LEAVES_LIGHT}"/><circle cx="11.5" cy="9" r="2.2" fill="{LEAVES_LIGHT}" opacity=".8"/>'
            f'<circle cx="7" cy="12" r="1.4" fill="{LEAVES_DARK}" opacity=".6"/><circle cx="12" cy="3.5" r="1" fill="{LEAVES_DARK}" opacity=".6"/>')


def trunk():
    return (f'<rect x="4" width="8" height="16" fill="{TRUNK}"/>'
            f'<path d="M6 2V7M9.5 6V13M6.5 10V15" stroke="{TRUNK_DARK}" stroke-width=".7" stroke-linecap="round"/>')


def flower():
    petals = "".join(f'<circle cx="{8 + 2.2 * dx}" cy="{6 + 2.2 * dy}" r="1.9" fill="{PINK}"/>' for dx, dy in ((0, -1), (1, 0), (0, 1), (-1, 0)))
    return (f'<path d="M8 8V16" stroke="{STEM}" stroke-width="1.3"/><path d="M8 13q3 -3 4.5 -1q-2 1.5 -4.5 1z" fill="{STEM}"/>'
            + petals + f'<circle cx="8" cy="6" r="1.5" fill="{YELLOW}"/><circle cx="7.5" cy="5.5" r=".45" fill="{WHITE}"/>')


def mushroom():
    return (f'<rect x="6" y="9" width="4" height="7" rx="1.5" fill="{CLOUD}"/>'
            f'<path d="M2 10a6 6 0 0 1 12 0z" fill="{RED}"/>'
            f'<circle cx="5.5" cy="7.5" r="1" fill="{WHITE}"/><circle cx="9.5" cy="5.5" r="1.2" fill="{WHITE}"/><circle cx="11.2" cy="8.5" r=".7" fill="{WHITE}"/>')


def yuzu():
    return (f'<circle cx="8" cy="10" r="5" fill="{YUZU}"/>'
            f'<circle cx="6.3" cy="8.3" r="1.3" fill="{WHITE}" opacity=".6"/>'
            f'<path d="M8 5q2.5 -3 5 -1.5q-2.5 2 -5 1.5z" fill="{LEAF}"/>')


MELON_RIND, MELON, SEED = "#4f9a3c", "#f2626b", "#3a1f14"
CARROT, CARROT_LINE, APPLE, APPLE_SHINE, CORN, HUSK, LETTUCE, LETTUCE_LIGHT = "#f28a2e", "#d06a18", "#e2463f", "#ff8a80", "#f5cf4a", "#8cc63f", "#76c043", "#b5e38a"


def watermelon():
    # A slice resting on its rind, at the bottom of the cell.
    return (f'<g transform="translate(0 3)"><path d="M1.5 6.5h13a6.5 6.5 0 0 1 -13 0z" fill="{MELON_RIND}"/>'
            f'<path d="M3 6.5h10a5 5 0 0 1 -10 0z" fill="{MELON}"/>'
            f'<circle cx="6" cy="8.5" r=".55" fill="{SEED}"/><circle cx="8" cy="10" r=".55" fill="{SEED}"/><circle cx="10" cy="8.5" r=".55" fill="{SEED}"/></g>')


def carrot():
    return (f'<path d="M6.5 6.5h4l-2 9z" fill="{CARROT}"/>'
            f'<path d="M7.4 9h1.6M7.9 11.5h1" stroke="{CARROT_LINE}" stroke-width=".7" stroke-linecap="round"/>'
            f'<path d="M8.5 6.8l-2.6-3.6M8.5 6.8l0-4.6M8.5 6.8l2.6-3.6" stroke="{LEAF}" stroke-width="1.3" stroke-linecap="round"/>')


def apple():
    return (f'<path d="M8 7.2c-1.6-1.4-5-1-5 2.6c0 3.3 2.4 6 5 5.2c2.6 .8 5-1.9 5-5.2c0-3.6-3.4-4-5-2.6z" fill="{APPLE}"/>'
            f'<ellipse cx="5.6" cy="9.6" rx="1" ry="1.5" fill="{APPLE_SHINE}" opacity=".7"/>'
            f'<path d="M8 7.2v-2.4" stroke="{TRUNK_DARK}" stroke-width=".9" stroke-linecap="round"/>'
            f'<ellipse cx="9.8" cy="4.8" rx="1.6" ry=".8" transform="rotate(-25 9.8 4.8)" fill="{LEAF}"/>')


def corn():
    kernels = "".join(f'<circle cx="{7 + 1.6 * (k % 2)}" cy="{5.5 + 1.6 * (k // 2)}" r=".55" fill="{YUZU}"/>' for k in range(9))
    return (f'<rect x="5.5" y="3.5" width="5" height="11.5" rx="2.5" fill="{CORN}"/>' + kernels
            + f'<path d="M5.5 15.5c-1.5-3-1.5-6 .5-8.5c.3 3 1 6 2 8.5z" fill="{HUSK}"/><path d="M10.5 15.5c1.5-3 1.5-6-.5-8.5c-.3 3-1 6-2 8.5z" fill="{HUSK}"/>')


def lettuce():
    return (f'<ellipse cx="8" cy="11.5" rx="6.5" ry="4.5" fill="{LETTUCE}"/>'
            f'<ellipse cx="8" cy="11" rx="4" ry="3" fill="{LETTUCE_LIGHT}"/>'
            f'<path d="M8 8.5v6M8 11l-2 -1.5M8 12.5l2 -1.5" stroke="{LETTUCE}" stroke-width=".7" stroke-linecap="round"/>')


FISH, FISH_DARK, BOWL, BOWL_DARK, MILK, CAN, CAN_DARK, LABEL, TUNA = "#7fb4e0", "#5b93c4", "#e46a6a", "#c24f55", "#fbfbf6", "#c9ced6", "#9aa2ad", "#5b93c4", "#f2a08a"
CHICKEN, CHICKEN_DARK, BONE, WORM, WORM_DARK, SEEDS, SEEDS_DARK, SACK = "#d98a46", "#b86c2e", "#f4ecdc", "#f29ab0", "#d9788f", "#e9c46a", "#c99a3e", "#c8a77a"


def fish():
    return (f'<path d="M2.5 12q5.5 -6.5 10 0q-4.5 6.5 -10 0z" fill="{FISH}"/>'
            f'<path d="M12 12l3 -3v6z" fill="{FISH_DARK}"/>'
            f'<path d="M6 12q1.5 -2.4 3 0q-1.5 2.4 -3 0z" fill="{FISH_DARK}" opacity=".45"/>'
            f'<circle cx="4.6" cy="11.2" r=".75" fill="{SEED}"/><circle cx="4.4" cy="11" r=".25" fill="{WHITE}"/>')


def milk():
    return (f'<path d="M2 11h12l-1.4 4.2a1.5 1.5 0 0 1 -1.4 .8H4.8a1.5 1.5 0 0 1 -1.4 -.8z" fill="{BOWL}"/>'
            f'<ellipse cx="8" cy="11" rx="6" ry="1.4" fill="{MILK}"/>'
            f'<path d="M3.6 13.4h8.8" stroke="{BOWL_DARK}" stroke-width=".8" stroke-linecap="round"/>'
            f'<circle cx="10.5" cy="10.8" r=".5" fill="{WHITE}"/>')


def tuna():
    return (f'<rect x="3" y="9" width="10" height="7" rx="1.2" fill="{CAN}"/>'
            f'<rect x="3" y="11" width="10" height="3" fill="{LABEL}"/>'
            f'<path d="M5.5 12.5q1.4 -1 2.8 0q-1.4 1 -2.8 0zM8.3 12.5l1 -.8v1.6z" fill="{WHITE}"/>'
            f'<ellipse cx="8" cy="9" rx="5" ry="1.3" fill="{CAN_DARK}"/><ellipse cx="8" cy="8.8" rx="3.8" ry=".9" fill="{TUNA}"/>')


def chicken():
    return (f'<path d="M3.5 12.5a4.5 4 0 1 1 6.5 2.8l-2 -1z" fill="{CHICKEN}"/>'
            f'<path d="M5 10.5q1.6 -2.2 4 -1.2" stroke="{CHICKEN_DARK}" stroke-width=".8" fill="none" stroke-linecap="round" opacity=".6"/>'
            f'<path d="M9.6 14.6l3.2 1.2" stroke="{BONE}" stroke-width="1.6" stroke-linecap="round"/>'
            f'<circle cx="13.4" cy="15" r="1" fill="{BONE}"/><circle cx="12.8" cy="16.2" r=".9" fill="{BONE}"/>')


def worm():
    return (f'<path d="M2.5 14.5q2 -4 4 0t4 0t3 -1.5" fill="none" stroke="{WORM}" stroke-width="2.2" stroke-linecap="round"/>'
            f'<path d="M4.5 13.2v1M8.5 14v1" stroke="{WORM_DARK}" stroke-width=".6" stroke-linecap="round"/>'
            f'<circle cx="13.6" cy="12.6" r=".35" fill="{SEED}"/>')


def seeds():
    grains = "".join(f'<ellipse cx="{x}" cy="{y}" rx=".9" ry=".6" transform="rotate({a} {x} {y})" fill="{SEEDS if k % 2 else SEEDS_DARK}"/>'
                     for k, (x, y, a) in enumerate(((4, 15, 20), (6, 14.2, -30), (8, 15.2, 10), (10, 14.4, 40), (12, 15.3, -15), (7, 13, 60), (9.5, 12.9, -40))))
    return (f'<path d="M3 15.8q5 -6 10 0z" fill="{SACK}" opacity=".35"/>' + grains)


def bone():
    return (f'<path d="M4.6 13.6L11.4 11.4" stroke="{BONE}" stroke-width="2.2" stroke-linecap="round"/>'
            f'<circle cx="3.6" cy="12.8" r="1.4" fill="{BONE}"/><circle cx="4.4" cy="15" r="1.4" fill="{BONE}"/>'
            f'<circle cx="11.6" cy="10" r="1.4" fill="{BONE}"/><circle cx="12.4" cy="12.2" r="1.4" fill="{BONE}"/>'
            f'<path d="M6 14.4L10.6 12.9" stroke="{CHICKEN}" stroke-width=".5" stroke-linecap="round" opacity=".35"/>')


FLY, FLY_WING = "#3a3f4a", "#d9ecff"


def fly():
    return (f'<ellipse cx="6.6" cy="10.6" rx="2.4" ry="1.4" transform="rotate(-25 6.6 10.6)" fill="{FLY_WING}" opacity=".8"/>'
            f'<ellipse cx="9" cy="10.2" rx="2.4" ry="1.4" transform="rotate(20 9 10.2)" fill="{FLY_WING}" opacity=".8"/>'
            f'<ellipse cx="8" cy="13" rx="2.8" ry="1.9" fill="{FLY}"/><circle cx="10.4" cy="12.6" r="1.3" fill="{FLY}"/>'
            f'<circle cx="10.9" cy="12.2" r=".45" fill="#e2534b"/>'
            f'<path d="M3 15.6q5 -1.4 10 0" stroke="{FLY}" stroke-width=".5" fill="none" stroke-linecap="round" opacity=".3"/>')


WATER, WATER_LIGHT, WATER_DEEP, FOAM = "#5fb3e6", "#9fd6f5", "#3f8fc8", "#e8f6ff"
LILY, LILY_DARK = "#6cc25a", "#4c9a3e"
CUSHION, CUSHION_LIGHT, CUSHION_DARK, TUFT = "#e98aa6", "#f7b6c9", "#c9637f", "#fbe3ea"
WICKER, WICKER_DARK, BLANKET = "#d9a560", "#a8783a", "#8fb8e8"
POT, POT_DARK, FENCE, FENCE_DARK, LAMP_POST, LAMP_LIGHT, ROCK, ROCK_LIGHT = "#d9774f", "#b35a37", "#e9c99a", "#b8945f", "#5f6b7a", "#ffe08a", "#9aa3ae", "#c3cad3"


def water():
    # The surface: a wavy top a little below the cell top (pets swim with their feet on the cell top).
    # The waterline is the cell top: a swimming pet is cut there, so the wave starts right at it.
    wave = "M0 1.2" + "".join("q2 -1.2 4 0" for _ in range(4)) + "V16H0Z"
    return (f'<path d="{wave}" fill="{WATER}" opacity=".9"/>'
            f'<path d="M0 1.2' + "".join("q2 -1.2 4 0" for _ in range(4)) + f'" stroke="{FOAM}" stroke-width="1" fill="none" stroke-linecap="round"/>'
            f'<path d="M3 8.5h3M10 11.5h3" stroke="{WATER_LIGHT}" stroke-width=".9" stroke-linecap="round"/>')


def water_deep():
    return (f'<rect width="16" height="16" fill="{WATER_DEEP}" opacity=".9"/>'
            f'<path d="M2.5 5h3M9.5 10h3M4 13.5h2" stroke="{WATER}" stroke-width=".9" stroke-linecap="round"/>')


def lily():
    # Water with a lily pad floating on it: a liquid tile itself, so the surface stays one floor.
    return (water()
            + f'<ellipse cx="8" cy="2.6" rx="5.5" ry="1.8" fill="{LILY}"/>'
            f'<path d="M8 2.6l3.5-1.3" stroke="{LILY_DARK}" stroke-width=".7" stroke-linecap="round"/>'
            f'<circle cx="5.5" cy="1.8" r="1.2" fill="{PINK}"/><circle cx="5.5" cy="1.8" r=".5" fill="{YELLOW}"/>')


def cushion():
    return (f'<path d="M1.5 11.5q0-2.5 3-3h7q3 .5 3 3v2.5q0 1.5-1.5 1.5h-10q-1.5 0-1.5-1.5z" fill="{CUSHION}"/>'
            f'<path d="M3 10.2q5-1.3 10 0" stroke="{CUSHION_LIGHT}" stroke-width="1.1" fill="none" stroke-linecap="round"/>'
            f'<circle cx="8" cy="12.5" r=".8" fill="{CUSHION_DARK}"/><path d="M1.2 9.6l1.2 1M14.8 9.6l-1.2 1" stroke="{TUFT}" stroke-width=".9" stroke-linecap="round"/>')


def basket():
    weave = "".join(f'<path d="M{x} 10.5v4.6" stroke="{WICKER_DARK}" stroke-width=".6"/>' for x in (3.5, 6, 8.5, 11, 13.5))
    return (f'<path d="M1 10h14l-1.2 5.2q-.2.8-1 .8H3.2q-.8 0-1-.8z" fill="{WICKER}"/>' + weave
            + f'<path d="M1 10q7-3.2 14 0" fill="{BLANKET}"/><rect x=".6" y="9.4" width="14.8" height="1.4" rx=".7" fill="{WICKER_DARK}"/>')


def rug():
    return (f'<rect x=".5" y="13" width="15" height="3" rx="1" fill="{CUSHION}"/>'
            f'<path d="M2 14.5h12" stroke="{TUFT}" stroke-width=".8" stroke-dasharray="1.5 1"/>')


def potted_plant():
    return (f'<path d="M4.5 11h7l-1 5h-5z" fill="{POT}"/><rect x="4" y="10" width="8" height="1.6" rx=".6" fill="{POT_DARK}"/>'
            f'<path d="M8 10V4.5" stroke="{STEM}" stroke-width="1"/>'
            f'<ellipse cx="5.6" cy="6.5" rx="2.4" ry="1.2" transform="rotate(-30 5.6 6.5)" fill="{LEAVES}"/>'
            f'<ellipse cx="10.4" cy="5.5" rx="2.4" ry="1.2" transform="rotate(30 10.4 5.5)" fill="{LEAVES_LIGHT}"/>'
            f'<ellipse cx="8" cy="3.6" rx="1.2" ry="2" fill="{LEAVES}"/>')


def fence():
    return (f'<path d="M3 5l1.2-1.6L5.4 5v11H3zM10.6 5l1.2-1.6L13 5v11h-2.4z" fill="{FENCE}"/>'
            f'<rect y="7" width="16" height="1.8" fill="{FENCE}"/><rect y="12" width="16" height="1.8" fill="{FENCE}"/>'
            f'<path d="M0 8.8H16M0 13.8H16" stroke="{FENCE_DARK}" stroke-width=".5"/>')


def lamp():
    return (f'<rect x="7.3" y="5" width="1.4" height="11" fill="{LAMP_POST}"/><rect x="5.5" y="14.8" width="5" height="1.2" rx=".5" fill="{LAMP_POST}"/>'
            f'<circle cx="8" cy="3.6" r="3.2" fill="{LAMP_LIGHT}" opacity=".35"/>'
            f'<path d="M5.8 2.2h4.4l-.8 3h-2.8z" fill="{LAMP_LIGHT}"/><path d="M5.3 2.2h5.4" stroke="{LAMP_POST}" stroke-width="1" stroke-linecap="round"/>')


def rock():
    return (f'<path d="M2 16q-.5-4 2.5-6q2-1.6 4.5-.6q3-.4 4.5 2.2q1.3 2.2.5 4.4z" fill="{ROCK}"/>'
            f'<path d="M4.5 11.6q2-1.4 4-.6" stroke="{ROCK_LIGHT}" stroke-width="1" fill="none" stroke-linecap="round"/>')


# (id, {es, en}, draw, kind, under): kind is "solid" (platform), "decor", "liquid" (water), "rest" (pets curl up on it) or "food:<category>".
# Diets: plant (capybara), fish, meat and milk (cats),
# bug and seed (tero).
TILES = [
    ("grass", ("Pasto", "Grass"), grass, "solid", "dirt"),
    ("dirt", ("Tierra", "Dirt"), dirt, "solid", None),
    ("wood", ("Madera", "Wood"), wood, "solid", None),
    ("stone", ("Piedra", "Stone"), stone, "solid", None),
    ("brick", ("Ladrillo", "Brick"), brick, "solid", None),
    ("bridge", ("Puente", "Bridge"), bridge, "solid", None),
    ("cloud", ("Nube", "Cloud"), cloud, "solid", None),
    ("leaves", ("Hojas", "Leaves"), leaves, "solid", None),
    ("trunk", ("Tronco", "Trunk"), trunk, "decor", None),
    ("flower", ("Flor", "Flower"), flower, "decor", None),
    ("mushroom", ("Hongo", "Mushroom"), mushroom, "decor", None),
    ("yuzu", ("Yuzu", "Yuzu"), yuzu, "food:plant", None),
    ("watermelon", ("Sandía", "Watermelon"), watermelon, "food:plant", None),
    ("carrot", ("Zanahoria", "Carrot"), carrot, "food:plant", None),
    ("apple", ("Manzana", "Apple"), apple, "food:plant", None),
    ("corn", ("Maíz", "Corn"), corn, "food:plant", None),
    ("lettuce", ("Lechuga", "Lettuce"), lettuce, "food:plant", None),
    ("fish", ("Pescado", "Fish"), fish, "food:fish", None),
    ("milk", ("Leche", "Milk"), milk, "food:milk", None),
    ("tuna", ("Atún", "Tuna"), tuna, "food:fish", None),
    ("chicken", ("Pollo", "Chicken"), chicken, "food:meat", None),
    ("worm", ("Gusano", "Worm"), worm, "food:bug", None),
    ("seeds", ("Semillas", "Seeds"), seeds, "food:seed", None),
    ("bone", ("Hueso", "Bone"), bone, "food:meat", None),
    ("fly", ("Mosca", "Fly"), fly, "food:bug", None),
    ("water", ("Agua", "Water"), water, "liquid", "water-deep"),
    ("water-deep", ("Agua profunda", "Deep water"), water_deep, "liquid", None),
    ("lily", ("Nenúfar", "Lily pad"), lily, "liquid", "water-deep"),
    ("cushion", ("Almohadón", "Cushion"), cushion, "rest", None),
    ("basket", ("Canasta", "Basket"), basket, "rest", None),
    ("rug", ("Alfombra", "Rug"), rug, "rest", None),
    ("potted-plant", ("Maceta", "Potted plant"), potted_plant, "decor", None),
    ("fence", ("Cerca", "Fence"), fence, "decor", None),
    ("lamp", ("Farol", "Lamp"), lamp, "decor", None),
    ("rock", ("Roca", "Rock"), rock, "decor", None),
]


def names(pair):
    es, en = pair
    return {"es": es, "en": en}


def tileset():
    """The `contributes.tiles` entry for plugin.json."""
    tiles = []
    for col, (tid, name, _, kind, under) in enumerate(TILES):
        tile = {"id": tid, "name": names(name), "col": col, "row": 0}
        if kind == "decor":
            tile["solid"] = False
        if kind == "liquid":
            tile["liquid"] = True
        if kind == "rest":
            tile["rest"] = True
        if kind.startswith("food:"):
            tile["food"] = kind.split(":")[1]
        if under:
            tile["under"] = under
        tiles.append(tile)
    return {"id": "meadow", "name": names(("Pradera", "Meadow")), "sprite": "tiles.svg", "size": S, "tiles": tiles}


# Prebuilt structures (`contributes.structures`), drawn as text maps: one character per cell.
LEGEND = {"G": "grass", "D": "dirt", "W": "wood", "S": "stone", "B": "brick", "R": "bridge", "C": "cloud",
          "L": "leaves", "T": "trunk", "F": "flower", "M": "mushroom", "Y": "yuzu", "X": "watermelon",
          "K": "carrot", "A": "apple", "N": "corn", "U": "lettuce", "P": "fish", "H": "milk", "Q": "tuna", "O": "chicken",
          "Z": "worm", "E": "seeds", "~": "water", "o": "lily", "c": "cushion", "b": "basket", "r": "rug",
          "p": "potted-plant", "f": "fence", "l": "lamp", "k": "rock"}

STRUCTURES = [
    ("house", ("Casita", "Little house"), """
...WWWW...
..WWWWWW..
.B......B.
.B..Y..AB.
.B......B.
GGGGGGGGGG
DDDDDDDDDD
"""),
    ("tree", ("Árbol", "Tree"), """
..LLLLL..
.LLLLLLL.
..LLLLL..
....T....
....T....
.F..T.MA.
GGGGGGGGG
DDDDDDDDD
"""),
    ("island", ("Isla flotante", "Floating island"), """
..A...Y...
GGGGGGGGGG
.DDDDDDDD.
..DDDDDD..
...DDDD...
"""),
    ("stairs", ("Escalera", "Stairs"), """
.......FGG
.....GGDDD
...GGDDDDD
.GGDDDDDDD
GDDDDDDDDD
"""),
    ("bridge", ("Puente", "Bridge"), """
.Y........K.
GGRRRRRRRRGG
DD........DD
DD........DD
"""),
    ("clouds", ("Nubes", "Clouds"), """
.......CCC
....CC....
.CCC......
"""),
    ("garden", ("Huerta", "Vegetable garden"), """
.K.N.U.X.K.
GGGGGGGGGGG
DDDDDDDDDDD
"""),
    ("cat-corner", ("Rincón del gato", "Cat corner"), """
WWWWW.......
.....P.H.Q..
GGGGGGGGGGGG
DDDDDDDDDDDD
"""),
    ("pond", ("Estanque", "Pond"), """
...k........F.
GGG~~~o~~~~GGG
DDD~~~~~~~~DDD
DDDD~~~~~~DDDD
DDDDDDDDDDDDDD
"""),
    ("cozy-corner", ("Rincón para dormir", "Cozy corner"), """
.l..c...b..rrp
WWWWWWWWWWWWWW
"""),
    ("meadow-feeder", ("Comedero del tero", "Lapwing feeder"), """
..Z..E.Z..
GGGGGGGGGG
.DDDDDDDD.
"""),
]


def structures():
    """The `contributes.structures` entries: tiles as [col, row, "<set>/<tile>"]."""
    out = []
    for sid, name, art in STRUCTURES:
        rows = [line for line in art.strip("\n").split("\n")]
        tiles = [[c, r, f"meadow/{LEGEND[ch]}"] for r, line in enumerate(rows) for c, ch in enumerate(line) if ch in LEGEND]
        out.append({"id": sid, "name": names(name), "tiles": tiles})
    return out


def write(dest):
    cells = "\n".join(f'<g transform="translate({i * S} 0)">{draw()}</g>' for i, (_, _, draw, _, _) in enumerate(TILES))
    width = len(TILES) * S
    (Path(dest) / "tiles.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{S}" viewBox="0 0 {width} {S}">\n{cells}\n</svg>\n')


if __name__ == "__main__":
    write(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[3] / "plugins/pets")
