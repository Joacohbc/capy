#!/usr/bin/env python3
"""Generates capy's built-in capybara: plugins/pets/capybara.svg and plugins/pets/plugin.json.

A worked example of the pet-creator workflow "draw it", in the style of capy's logo
(assets/capy.svg): flat geometric shapes, no outlines, three browns, a dot eye and a pill
nostril. The head is the logo's head path, mirrored to face right, on a loaf-shaped body with
stubby legs. One parametric pose function is sampled over time for every animation, so frames
interpolate smoothly.

    python3 skills/pet-creator/examples/capybara.py [plugin-dir]   # default: plugins/pets
"""
import json
import math
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import tiles  # noqa: E402  (sibling example: the tileset pets walk on)

W, H = 32, 24
# capy's logo palette (assets/capy.svg): flat shapes, no outlines, three browns.
FUR, SHADE, DARK, INK = "#b07a52", "#96613f", "#7a4b2f", "#2a1810"
MOUTH, YUZU, LEAF, ZZZ, DROP = "#5a2c1c", "#f39a2c", "#7cc35a", "#dcdce6", "#a6d8ff"
CRUMBS = ("#7cc35a", "#f39a2c", "#f2626b")
# Ripples on the water around a swimming pet: the tileset's foam colour.
RIPPLE = tiles.FOAM
# capy draws a swimming pet 40 % of its height lower and clips it there: the waterline, in frame units.
WATERLINE = H * 0.6

# The head is the logo's head, mirrored to face right: x' = HEAD_X + HEAD_K * (24 - x), y' = HEAD_K * y.
HEAD_X, HEAD_K = 15.6, 0.7
LOGO_HEAD = "M2 12c0-3.3 2.7-6 6-6h7.5c3.6 0 6.5 2.9 6.5 6.5V15c0 2.8-2.2 5-5 5H8c-3.3 0-6-2.7-6-6z"
LOGO_MUZZLE = "M2 13.5h6.5c1.1 0 2 .9 2 2V20H8c-3.3 0-6-2.7-6-6z"
NECK = (22, 12)                                  # head pivot
BODY = (2, 8.5, 22, 13, 6.5)                     # x, y, w, h, radius: a loaf, like the logo's head
BODY_BOTTOM = BODY[1] + BODY[3]
HIPS = {"rf": 6.2, "rn": 9.2, "ff": 17.2, "fn": 20.2}
HIP_Y = 20.4
LEG = 3.5


def hx(x):
    return HEAD_X + HEAD_K * (24 - x)


def hy(y):
    return HEAD_K * y


def g(transform, *children):
    inner = "".join(children)
    return f'<g transform="{transform}">{inner}</g>' if transform else inner


def leg(name, angle=0.0, length=LEG):
    x, y = HIPS[name], HIP_Y
    color = DARK if name.endswith("f") else SHADE
    return g(f"rotate({angle:.2f} {x} {y})", f'<rect x="{x - 1.5:.2f}" y="{y - 2:.2f}" width="3" height="{length + 2:.2f}" rx="1.5" fill="{color}"/>')


def eye(kind):
    x, y = hx(13.5), hy(10.5)
    if kind == "closed":
        return f'<path d="M{x - 1:.2f} {y + 0.3:.2f}q1 -1 2 0" fill="none" stroke="{INK}" stroke-width=".7" stroke-linecap="round"/>'
    if kind == "half":
        return f'<rect x="{x - 1:.2f}" y="{y - 0.1:.2f}" width="2" height=".75" rx=".37" fill="{INK}"/>'
    r = 1.3 if kind == "wide" else 1.05
    dx, dy = (0.3, 0.45) if kind == "down" else (0, -0.35 if kind == "look" else 0)
    return f'<circle cx="{x + dx:.2f}" cy="{y + dy:.2f}" r="{r}" fill="{INK}"/>' + glint(x + dx, y + dy, r)


def glint(x, y, r):
    """A catchlight that makes an open eye look alive."""
    return f'<circle cx="{x + r * 0.38:.2f}" cy="{y - r * 0.38:.2f}" r="{r * 0.34:.2f}" fill="#ffffff" opacity=".85"/>'


def head(p):
    mirror = f"translate({HEAD_X + HEAD_K * 24} 0) scale({-HEAD_K} {HEAD_K})"
    m = p.get("mouth", 0)
    mouth = f'<ellipse cx="{hx(6):.2f}" cy="{hy(17.2) + 0.4 * m:.2f}" rx="{0.6 + 0.4 * m:.2f}" ry="{0.25 + 1.0 * m:.2f}" fill="{MOUTH}"/>' if m > 0.05 else ""
    nose = p.get("nose", 0)
    nostril = f'<rect x="{hx(5.5):.2f}" y="{hy(11) + nose:.2f}" width="{HEAD_K * 2:.2f}" height="{HEAD_K * 1.5 + abs(nose) * 0.4:.2f}" rx=".52" fill="{INK}"/>'
    yuzu = ""
    if p.get("yuzu"):
        yuzu = (f'<circle cx="23.6" cy="2.6" r="1.9" fill="{YUZU}"/>'
                f'<ellipse cx="24.6" cy=".8" rx="1" ry=".5" transform="rotate(-30 24.6 .8)" fill="{LEAF}"/>')
    ear = g(f'rotate({p.get("ear", 0):.2f} {hx(16.5):.2f} {hy(8):.2f})', f'<circle cx="{hx(16.5):.2f}" cy="{hy(5.5):.2f}" r="{HEAD_K * 2.5:.2f}" fill="{DARK}"/>')
    return g(f'translate({p.get("hx", 0):.2f} {p.get("hy", 0):.2f}) rotate({p.get("hrot", 0):.2f} {NECK[0]} {NECK[1]})',
             ear,
             g(mirror, f'<path d="{LOGO_HEAD}" fill="{FUR}"/><path d="{LOGO_MUZZLE}" fill="{SHADE}"/>'),
             nostril, mouth, eye(p.get("eye", "open")), yuzu)


def capybara(p):
    """One frame from pose parameters (all optional)."""
    pose = p.get("pose", "stand")
    bx, by = p.get("bx", 0), p.get("by", 0)
    legs = p.get("legs", {})
    length = p.get("leg", LEG)
    sy = p.get("bsy", 1)
    b = BODY_BOTTOM
    body_t = f'translate({bx:.2f} {by:.2f}) rotate({p.get("brot", 0):.2f} {p.get("bpx", 12.5)} {p.get("bpy", b)}) translate(0 {b}) scale(1 {sy:.3f}) translate(0 {-b})'
    far = near = extra = ""
    if pose == "stand":
        far = g(f"translate({bx:.2f} {by:.2f})", leg("rf", legs.get("rf", 0), length), leg("ff", legs.get("ff", 0), length))
        near = g(f"translate({bx:.2f} {by:.2f})", leg("rn", legs.get("rn", 0), length), leg("fn", legs.get("fn", 0), length))
    elif pose == "sit":
        extra = f'<rect x="15" y="21.6" width="3.4" height="2.2" rx="1.1" fill="{SHADE}"/><rect x="18.6" y="21.6" width="3.4" height="2.2" rx="1.1" fill="{SHADE}"/>'
    elif pose == "lie":
        extra = f'<rect x="18" y="22.3" width="3.6" height="1.6" rx=".8" fill="{SHADE}"/><rect x="4.4" y="22.3" width="3.6" height="1.6" rx=".8" fill="{DARK}"/>'
    x, y, w, h, r = BODY
    body = f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{FUR}"/>'
    unsquash = f"translate(0 {b}) scale(1 {1 / sy:.3f}) translate(0 {-b})"
    return far + g(body_t, body, g(unsquash, head(p))) + near + extra + "".join(p.get("extras", []))


# --- Animations: (name, frames, fps, weight, loop, speed, pose(i, n)) ------------------------------

def ease(i, n):
    return math.sin(math.pi * i / (n - 1))


def breathe(i, n, blink_at=(13, 14), twitch_at=6):
    ph = 2 * math.pi * i / n
    e = "closed" if i == blink_at[0] else "half" if i == blink_at[1] else "open"
    return {"bsy": 1 + 0.035 * math.sin(ph), "hy": -0.25 * math.sin(ph), "eye": e, "ear": 16 if i == twitch_at else 0}


def look(i, n):
    e = ease(i, n)
    return {"hrot": -12 * e, "eye": "look" if 0.3 < e else "open", "ear": -12 * e, "bsy": 1 + 0.03 * e}


def sniff(i, n):
    return {"nose": 0.25 * (1 if i % 2 else -1) * ease(i, n), "hrot": -4 * math.sin(math.pi * i / 3) * ease(i, n), "hx": 0.4 * ease(i, n)}


def yawn(i, n):
    e = ease(i, n) ** 1.5
    return {"hrot": -10 * e, "mouth": e, "eye": "closed" if e > 0.4 else "open", "ear": -15 * e, "bsy": 1 + 0.05 * e}


def shake(i, n):
    k = 1 - i / n
    a = 9 * math.sin(4 * math.pi * i / (n - 1)) * k
    drops = []
    if 2 <= i <= 9:
        u = (i - 2) / 7
        for x0, y0, dx, dy in ((6, 12, -4, -7), (13, 9, 1, -7), (22, 6, 6, -4), (9, 17, -5, -3)):
            drops.append(f'<circle cx="{x0 + dx * u:.2f}" cy="{max(1.0, y0 + dy * u + 8 * u * u):.2f}" r=".6" fill="{DROP}" opacity="{1 - u:.2f}"/>')
    return {"brot": a, "bpx": 13, "bpy": 15, "ear": 25 * math.sin(6 * math.pi * i / n) * k, "eye": "closed" if 1 <= i <= 8 else "open", "extras": drops}


def walk(amp, bob):
    def pose(i, n):
        ph = 2 * math.pi * i / n
        a, b = math.sin(ph), math.sin(ph + math.pi)
        # Chibi bounce: the whole body hops a little on every step.
        return {"legs": {"rn": amp * a, "ff": amp * a, "rf": amp * b, "fn": amp * b},
                "by": -bob * abs(math.sin(ph)), "bsy": 1 - 0.03 * abs(math.cos(ph)), "hy": 0.3 * math.sin(2 * ph + 0.6), "hrot": 3 * math.sin(2 * ph)}
    return pose


def sit(yuzu):
    def pose(i, n):
        p = breathe(i, n, blink_at=(11, 12), twitch_at=4)
        return {**p, "pose": "sit", "brot": -7, "bpx": 5, "by": 1.8, "hrot": 6, "hy": 0.4 + p["hy"], "yuzu": yuzu}
    return pose


def sleep(i, n):
    ph = 2 * math.pi * i / n
    zs = []
    for k in range(3):
        u = (i / n + k / 3) % 1
        zs.append(f'<text x="{26 + 3 * u:.2f}" y="{8.5 - 6.5 * u:.2f}" font-family="sans-serif" font-weight="700" font-size="{2.6 + 2 * u:.2f}" fill="{ZZZ}" opacity="{math.sin(math.pi * u):.2f}">z</text>')
    return {"pose": "lie", "by": 1.6, "bsy": 0.86 + 0.04 * math.sin(ph), "hx": -0.6, "hy": 2.6, "hrot": 6, "eye": "half", "ear": -10, "extras": zs}


def drag(i, n):
    ph = 2 * math.pi * i / n
    # Longer dangling legs, so the paddling shows below the ball body.
    return {"by": -2.2, "eye": "wide", "ear": -25, "leg": 4.6, "hrot": 3 * math.sin(ph),
            "legs": {k: 30 * math.sin(ph + o) for k, o in (("rf", 0), ("rn", math.pi), ("ff", math.pi / 2), ("fn", 3 * math.pi / 2))}}


def fall(i, n):
    f = 5 * math.sin(math.pi * i / 2)
    return {"by": -2.4, "eye": "wide", "ear": -30, "mouth": 0.35, "leg": 4.2, "legs": {"rf": 40 + f, "rn": 34 - f, "ff": -40 - f, "fn": -34 + f}}


def land(i, n):
    s = [0.78, 0.84, 0.93, 1.05, 1.01, 1.0][i]
    return {"bsy": s, "by": (1 - s) * 4, "leg": LEG - (1 - s) * 3, "hy": (1 - s) * 5, "eye": "closed" if i < 2 else "open",
            "legs": {"rf": 50 * (1 - s), "rn": 40 * (1 - s), "ff": -50 * (1 - s), "fn": -40 * (1 - s)}}


def munch(happy):
    """Head down to the food at its snout, chewing three times per loop; crumbs fly off."""
    def pose(i, n):
        ph = 6 * math.pi * i / n
        chew = (1 + math.sin(ph)) / 2
        crumbs = []
        for k, color in enumerate(CRUMBS):
            u = ((i / n) * 3 + k / 3) % 1
            crumbs.append(f'<circle cx="{29 + (k - 1) * 1.6 * u:.2f}" cy="{17.5 - 2.5 * u + 6 * u * u:.2f}" r=".5" fill="{color}" opacity="{1 - u:.2f}"/>')
        eye = "closed" if happy else ("half" if i % 6 == 5 else "open")
        return {"hrot": 14 + 2 * math.sin(ph), "hy": 1.0, "hx": -0.6, "mouth": 0.12 + 0.3 * chew, "eye": eye,
                "ear": 8 * math.sin(ph / 3), "bsy": 1 + (0.03 if happy else 0.015) * math.sin(ph), "extras": crumbs}
    return pose


def peek(scared):
    """At an edge with a drop ahead: leans over, looks down, then leans back (plays once)."""
    def pose(i, n):
        lean = min(1.0, i / 4, (n - 1 - i) / 3)
        lean = 0.5 - 0.5 * math.cos(math.pi * max(0.0, lean))
        p = {"brot": 5 * lean, "bpx": 5, "bpy": BODY_BOTTOM, "hrot": 16 * lean, "hx": -0.9 * lean,
             "eye": "down" if lean > 0.5 else "open", "ear": -12 * lean,
             "legs": {"ff": -6 * lean, "fn": -6 * lean}}
        if not scared:
            if i == 9:
                p["eye"] = "half"
            p["ear"] += 10 if i == 7 else 0
            return p
        if 5 <= i <= 11:
            p["hx"] += 0.35 * (1 if i % 2 else -1)
            p["eye"] = "wide"
            u = (i - 5) / 6
            p["extras"] = [f'<path d="M17.6 {2.6 + 2 * u:.2f}q.9 1.3 0 2a.8 .8 0 0 1 0 -2z" fill="{DROP}" opacity="{1 - 0.6 * u:.2f}"/>']
        return p
    return pose


def climb(i, n):
    """A hop onto a step (plays once, ~0.28 s): crouch, push off with the hind legs, tuck, touch down."""
    return [
        {"bsy": 0.9, "by": 0.6, "legs": {"rf": 8, "rn": 8, "ff": -6, "fn": -6}},
        {"brot": -6, "bpx": 6, "by": -0.1, "eye": "look", "legs": {"rf": 38, "rn": 32, "ff": -34, "fn": -40}},
        {"brot": -5, "bpx": 6, "by": -0.8, "leg": 2.8, "legs": {"rf": 22, "rn": 16, "ff": -18, "fn": -24}},
        {"brot": 3, "bpx": 18, "by": -0.4, "legs": {"rf": 6, "rn": 0, "ff": -12, "fn": -8}},
        {"bsy": 0.94, "by": 0.4},
    ][i]


def ripples(i, n, front=29.5, back=2.5, y=None):
    """Two rings spreading on the water in front of and behind a swimmer, just above the waterline."""
    y = WATERLINE - 0.5 if y is None else y
    out = []
    for x0, k in ((front, 0), (back, 0.5)):
        u = (i / n + k) % 1
        w = 1.5 + 3 * u
        out.append(f'<path d="M{x0 - w / 2:.2f} {y:.2f}q{w / 2:.2f} -{0.5 + 0.5 * u:.2f} {w:.2f} 0" fill="none" stroke="{RIPPLE}" stroke-width=".6" stroke-linecap="round" opacity="{1 - u:.2f}"/>')
    return out


def swim(i, n):
    """Paddling with the head up; under the waterline only the back and head show."""
    ph = 2 * math.pi * i / n
    return {"by": -1.4, "hy": -0.5 + 0.3 * math.sin(ph), "hrot": -4, "ear": 6 * math.sin(ph), "leg": 4.2,
            "legs": {k: 34 * math.sin(ph + o) for k, o in (("rf", 0), ("rn", math.pi), ("ff", math.pi), ("fn", 0))},
            "extras": ripples(i, n)}


def curl(i, n):
    """Curled up on a cushion: lying low, head tucked in, slow breathing."""
    ph = 2 * math.pi * i / n
    return {"pose": "lie", "by": 1.9, "bsy": 0.84 + 0.03 * math.sin(ph), "hx": -1.4, "hy": 3.2, "hrot": 12, "eye": "closed", "ear": -14}


def purr(i, n):
    """Being petted: sits, eyes closed, leaning into the hand and back."""
    ph = 2 * math.pi * i / n
    p = sit(False)(i, n)
    return {**p, "eye": "closed", "hrot": p["hrot"] - 6 + 7 * math.sin(ph), "ear": 12 * math.sin(2 * ph), "mouth": 0.15}


ROWS = [
    ("idle", 16, 10, 5, True, 1, breathe),
    ("idle", 16, 12, 2, False, 1, look),
    ("idle", 12, 12, 2, False, 1, sniff),
    ("idle", 16, 12, 1, False, 1, yawn),
    ("idle", 12, 16, 1, False, 1, shake),
    ("walk", 8, 12, 3, True, 1, walk(28, 0.8)),
    ("walk", 8, 18, 1, True, 2.2, walk(40, 1.5)),
    ("sit", 16, 8, 3, True, 1, sit(False)),
    ("sit", 16, 8, 1, True, 1, sit(True)),
    ("sleep", 16, 6, 1, True, 1, sleep),
    ("drag", 8, 14, 1, True, 1, drag),
    ("fall", 4, 14, 1, True, 1, fall),
    ("land", 6, 20, 1, False, 1, land),
    ("eat", 12, 10, 2, True, 1, munch(False)),
    ("eat", 12, 10, 1, True, 1, munch(True)),
    ("peek", 16, 10, 2, False, 1, peek(False)),
    ("peek", 16, 10, 1, False, 1, peek(True)),
    ("climb", 5, 18, 1, False, 1, climb),
    ("swim", 8, 10, 1, True, 1, swim),
    ("curl", 16, 6, 1, True, 1, curl),
    ("pet", 12, 10, 1, True, 1, purr),
]


AUDIT_PAD = 8


def write_audit(path, rows, draw, w, h):
    """An unclipped copy of a sheet with AUDIT_PAD px around each cell, to find poses that leave their cell."""
    p = AUDIT_PAD
    cols = max(r[1] for r in rows)
    cells = [f'<g transform="translate({i * (w + 2 * p) + p} {row * (h + 2 * p) + p})">{draw(pose(i, frames))}</g>'
             for row, (_, frames, _, _, _, _, pose) in enumerate(rows) for i in range(frames)]
    defs = getattr(draw, "defs", "")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{cols * (w + 2 * p)}" height="{len(rows) * (h + 2 * p)}">'
                    f'<defs>{defs}</defs>' + "".join(cells) + "</svg>")


def write_sheet(dest, file, rows, draw, w=W, h=H):
    """Writes one sprite sheet (a row per variant, every frame clipped to its cell) and returns its animations."""
    cols = max(r[1] for r in rows)
    cells, animations = [], {}
    for row, (name, frames, fps, weight, loop, speed, pose) in enumerate(rows):
        for i in range(frames):
            # Clipped to its cell: a pose that pokes out (a lowered snout) must not bleed into the neighbor frame.
            cells.append(f'<g transform="translate({i * w} {row * h})" clip-path="url(#cell)">{draw(pose(i, frames))}</g>')
        variant = {"row": row, "frames": frames, "fps": fps}
        if weight != 1:
            variant["weight"] = weight
        if not loop:
            variant["loop"] = False
        if speed != 1:
            variant["speed"] = speed
        animations.setdefault(name, []).append(variant)
    defs = getattr(draw, "defs", "")
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{cols * w}" height="{len(rows) * h}" viewBox="0 0 {cols * w} {len(rows) * h}">\n'
           f'<defs><clipPath id="cell"><rect width="{w}" height="{h}"/></clipPath>{defs}</defs>\n' + "\n".join(cells) + "\n</svg>\n")
    (Path(dest) / file).write_text(svg)
    print(f"wrote {Path(dest) / file} ({cols * w}x{len(rows) * h})")
    if os.environ.get("PET_AUDIT"):
        write_audit(Path(os.environ["PET_AUDIT"]) / file, rows, draw, w, h)
    return {k: v[0] if len(v) == 1 else v for k, v in animations.items()}


def main():
    """Writes every built-in pet, the tileset, the prebuilt structures and plugin.json."""
    import cat  # noqa: E402  (siblings that reuse this file's poses and sheet writer)
    import tero  # noqa: E402

    dest = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[3] / "plugins/pets")
    pets = [{"id": "capybara", "name": {"es": "Capibara", "en": "Capybara"}, "diet": ["plant"], "swims": True, "sprite": "capybara.svg", "frame": [W, H], "scale": 2, "speed": 22,
             "animations": write_sheet(dest, "capybara.svg", ROWS, capybara)}]
    pets += cat.build(dest)
    pets += tero.build(dest)
    tiles.write(dest)
    manifest = {
        "id": "pets", "name": "Pets", "version": "2.0.0", "permissions": [],
        "contributes": {"pets": pets, "tiles": [tiles.tileset()], "structures": tiles.structures()},
    }
    (dest / "plugin.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"wrote {dest / 'plugin.json'}")


if __name__ == "__main__":
    main()
