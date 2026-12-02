#!/usr/bin/env python3
"""Generates the built-in tero (southern lapwing) for plugins/pets: a pet that flies ("flies": true).

Original art in the flat style of capy's logo (geometric shapes, no outlines): a grey-brown back,
white belly, black breast and throat, a thin black crest, red eye and legs, a pink bill with a black
tip, and wings with a white bar and black primaries. Its own pose parameters (a bird is not a
capybara) are sampled over time per animation, like capybara.py. It adds `fly` (flapping, plus a
glide) and `climb` (a hop with a wing flick) to the usual set.

Run through capybara.py, which writes plugin.json:  python3 skills/pet-creator/examples/capybara.py
"""
import math

import capybara as cb

W, H = cb.W, cb.H
BACK, BACK_DARK, HEAD, BLACK, WHITE = "#8e8a7c", "#6f6b5f", "#a8a69c", "#24242a", "#f3f2ec"
RED, BILL, BRONZE, INK = "#d8434b", "#ea8a8a", "#a08a52", "#1b1b20"

HIPS = {"f": 12.6, "n": 15.0}
HIP_Y = 16.4
LEG = 7.2
NECK = (19.5, 10)
SHOULDER = (15.6, 10.2)


def g(transform, *children):
    return cb.g(transform, *children)


def leg(name, angle, length):
    x, y = HIPS[name], HIP_Y
    color = RED if name == "n" else "#b8353d"
    return g(f"rotate({angle:.2f} {x} {y})",
             f'<path d="M{x} {y}V{y + length:.2f}l1.6 .2" fill="none" stroke="{color}" stroke-width="1" stroke-linecap="round" stroke-linejoin="round"/>')


def wing(angle, far):
    """A spread wing hinged at the shoulder, pointing back (angle 0) and up (angle ~90, clockwise)."""
    fill = BACK_DARK if far else BACK
    x, y = SHOULDER
    clip = "wingfar" if far else "wing"
    # A tapered wing with a rounded leading edge and three feather tips; the white bar and black
    # primaries are bands clipped to it. Scaled so a raised wing still fits in the 24 px cell.
    return g(f"translate({x - (0.8 if far else 0)} {y - (0.3 if far else 0)}) rotate({min(angle, 70):.2f}) scale(.74)",
             f'<path d="{WING}" fill="{fill}"/>',
             f'<g clip-path="url(#{clip})"><path d="M-4.6 -4L-5.6 5H-7.2L-6.2 -4Z" fill="{WHITE}"/>'
             f'<path d="M-6.2 -4L-7.2 5H-14V-4Z" fill="{BLACK}"/></g>')


WING = "M1 -1.2Q-5 -2.8 -12.6 -0.8L-10.4 .5L-11.6 1.2L-9.2 1.8L-9.8 2.5Q-4 3.8 1 2.6Z"


def eye(kind):
    x, y = 22.3, 6.2
    if kind == "closed":
        return f'<path d="M{x - .8:.2f} {y + .2:.2f}q.8 -.8 1.6 0" fill="none" stroke="{INK}" stroke-width=".55" stroke-linecap="round"/>'
    if kind == "half":
        return f'<rect x="{x - .8:.2f}" y="{y - .1:.2f}" width="1.6" height=".6" rx=".3" fill="{INK}"/>'
    r = 1.05 if kind == "wide" else 0.85
    dx, dy = (0.25, 0.35) if kind == "down" else (0, -0.3 if kind == "look" else 0)
    return (f'<circle cx="{x + dx:.2f}" cy="{y + dy:.2f}" r="{r}" fill="{RED}"/><circle cx="{x + dx + .1:.2f}" cy="{y + dy:.2f}" r="{r * 0.5:.2f}" fill="{INK}"/>'
            + cb.glint(x + dx, y + dy, r * 0.8))


def head(p):
    m = p.get("mouth", 0)
    lower = f'<path d="M24.6 7.4L28.2 7.6L24.6 8.1Z" fill="{BILL}" transform="rotate({12 * m:.2f} 24.6 7.4)"/>'
    # A short tapered crest growing from the crown, so it never floats over the back.
    crest = g(f'rotate({p.get("crest", 0):.2f} 20.4 4.4)',
              f'<path d="M21.2 3.8Q18.4 2.2 15.6 3.2Q18.2 3.6 19.6 5.6Z" fill="{BLACK}"/>')
    return g(f'translate({p.get("hx", 0):.2f} {p.get("hy", 0):.2f}) rotate({p.get("hrot", 0):.2f} {NECK[0]} {NECK[1]})',
             crest,
             f'<path d="M18 11.5Q18.5 7.5 20 6.5L23 7.5Q22.6 10.5 22 12.6Z" fill="{HEAD}"/>',
             f'<circle cx="21.6" cy="6.6" r="3.2" fill="{HEAD}"/>',
             f'<path d="M23.4 5.4Q24.6 6 24.7 7.2L23 7.5Z" fill="{BLACK}"/>',
             f'<path d="M21.4 3.7Q23.6 3.8 24.6 6" fill="none" stroke="{WHITE}" stroke-width=".45" stroke-linecap="round" opacity=".8"/>',
             f'<path d="M24.6 6.6L28.6 7.4L24.6 7.6Z" fill="{BILL}"/><path d="M27.2 7.1L28.6 7.4L27.2 7.5Z" fill="{BLACK}"/>',
             lower,
             f'<path d="M23.2 8.2Q23.6 10 22.4 12.4L20.6 12Q21.8 10 22 8Z" fill="{BLACK}"/>',
             eye(p.get("eye", "open")))


def tero(p):
    pose = p.get("pose", "stand")
    by, bsy = p.get("by", 0), p.get("bsy", 1)
    legs = p.get("legs", {})
    length = p.get("leg", LEG)
    if pose == "crouch":
        by, length = by + 5, min(length, 2.2)
    body_t = f'translate({p.get("bx", 0):.2f} {by:.2f}) rotate({p.get("brot", 0):.2f} 14 13) translate(0 17) scale(1 {bsy:.3f}) translate(0 -17)'
    wings = p.get("wings")
    far_wing = g(body_t, wing(wings + 12, True)) if wings is not None else ""
    near_wing = g(body_t, wing(wings, False)) if wings is not None else ""
    folded = "" if wings is not None else (
        f'<path d="M9 10.6Q15.5 8.6 20.6 10.8Q15 13.2 8 14Z" fill="{BACK_DARK}"/>'
        f'<path d="M11.4 10.6Q15.6 9.5 18.8 10.8" fill="none" stroke="{BRONZE}" stroke-width=".8" stroke-linecap="round"/>'
        f'<path d="M8 14L3.8 12.8L9.4 12.2Z" fill="{BLACK}"/><circle cx="19.6" cy="11" r=".45" fill="{RED}"/>')
    body = (f'<path d="M6.6 11.2L2.6 13.2L7 14.2Z" fill="{BLACK}"/>'
            f'<ellipse cx="14" cy="12.8" rx="8" ry="4.4" transform="rotate(-8 14 12.8)" fill="{BACK}"/>'
            f'<path d="M7.5 15Q14 18.6 21.4 13.6Q21.6 16.4 17 17.3Q11 18 7.5 15Z" fill="{WHITE}"/>'
            f'<ellipse cx="20.2" cy="12.4" rx="2.4" ry="3.4" fill="{BLACK}"/>')
    lg = ""
    if pose != "fly":
        lg = g(f'translate({p.get("bx", 0):.2f} {by:.2f})', leg("f", legs.get("f", 0), length), leg("n", legs.get("n", 0), length))
    else:  # legs trail behind in flight
        lg = g(f'translate({p.get("bx", 0):.2f} {by:.2f})', leg("f", 70, 6), leg("n", 64, 6))
    return (far_wing + lg + g(body_t, body, folded, head(p)) + near_wing + "".join(p.get("extras", [])))


# --- Animations ----------------------------------------------------------------------------------

def stand(i, n):
    ph = 2 * math.pi * i / n
    e = "closed" if i == n - 3 else "half" if i == n - 2 else "open"
    return {"hy": 0.25 * math.sin(ph), "crest": 6 * math.sin(ph), "bsy": 1 + 0.02 * math.sin(ph), "eye": e}


def look(i, n):
    e = cb.ease(i, n)
    return {"hrot": -14 * e, "eye": "look" if e > 0.3 else "open", "crest": 10 * e}


def call(i, n):
    """«teru-teru»: bill opens twice, sound marks fly off."""
    m = max(0.0, math.sin(4 * math.pi * i / (n - 1)))
    marks = []
    if m > 0.2:
        marks.append(f'<path d="M29 5.2l1.6 -1.2M29.4 7.2h1.8" stroke="{WHITE}" stroke-width=".55" stroke-linecap="round" opacity="{m:.2f}"/>')
    return {"mouth": m, "hrot": -6 * m, "crest": 14 * m, "extras": marks}


def stretch(i, n):
    """Shows its wings (and red spurs) and folds them back."""
    e = cb.ease(i, n)
    return {"wings": 20 + 70 * e, "crest": 8 * e, "eye": "closed" if 0.4 < e else "open"}


def walk(amp, bob):
    def pose(i, n):
        ph = 2 * math.pi * i / n
        return {"legs": {"f": amp * math.sin(ph), "n": -amp * math.sin(ph)}, "hx": bob * math.sin(2 * ph), "by": -0.3 * abs(math.sin(ph)), "crest": 5 * math.sin(2 * ph)}
    return pose


def crouch(i, n):
    p = stand(i, n)
    return {**p, "pose": "crouch", "hy": 1 + p["hy"]}


def sleep(i, n):
    ph = 2 * math.pi * i / n
    zs = []
    for k in range(3):
        u = (i / n + k / 3) % 1
        zs.append(f'<text x="{24 + 3 * u:.2f}" y="{9 - 6.5 * u:.2f}" font-family="sans-serif" font-weight="700" font-size="{2.6 + 2 * u:.2f}" fill="{cb.ZZZ}" opacity="{math.sin(math.pi * u):.2f}">z</text>')
    return {"pose": "crouch", "hx": -2.4, "hy": 3.2, "hrot": -12, "eye": "closed", "crest": -10, "bsy": 1 + 0.03 * math.sin(ph), "extras": zs}


def flap(fast):
    def pose(i, n):
        a = 25 + 55 * math.cos(2 * math.pi * i / n)
        return {"wings": a, "by": 0.6 * math.sin(2 * math.pi * i / n), "eye": "wide" if fast else "open",
                "legs": {"f": 14 * math.sin(2 * math.pi * i / n), "n": -14 * math.sin(2 * math.pi * i / n)}, "leg": 6.6, "crest": -12}
    return pose


def fly(i, n):
    ph = 2 * math.pi * i / n
    return {"pose": "fly", "wings": 25 + 55 * math.cos(ph), "by": 0.6 * math.sin(ph), "brot": -6, "hx": 0.8, "crest": -16}


def glide(i, n):
    ph = 2 * math.pi * i / n
    return {"pose": "fly", "wings": 66 + 4 * math.sin(ph), "by": 0.4 * math.sin(ph), "brot": -4, "hx": 0.8, "crest": -18}


def land(i, n):
    s = [0.86, 0.9, 0.96, 1.03, 1.01, 1.0][i]
    return {"bsy": s, "by": (1 - s) * 6, "wings": [80, 60, 40, None, None, None][i], "leg": LEG - (1 - s) * 8}


def peck(i, n):
    ph = 2 * math.pi * 3 * i / n
    down = max(0.0, math.sin(ph))
    crumbs = []
    for k, color in enumerate(cb.CRUMBS):
        u = ((i / n) * 3 + k / 3) % 1
        crumbs.append(f'<circle cx="{28 + (k - 1) * 1.5 * u:.2f}" cy="{21 - 2 * u + 5 * u * u:.2f}" r=".45" fill="{color}" opacity="{1 - u:.2f}"/>')
    return {"hrot": 10 + 42 * down, "hx": 1.2 * down, "hy": 1.5 * down, "brot": 6 * down, "crest": 8 * down, "extras": crumbs}


def peek(scared):
    def pose(i, n):
        lean = min(1.0, i / 4, (n - 1 - i) / 3)
        lean = 0.5 - 0.5 * math.cos(math.pi * max(0.0, lean))
        p = {"brot": 8 * lean, "hrot": 26 * lean, "hx": 0.8 * lean, "eye": "down" if lean > 0.5 else "open", "crest": 10 * lean}
        if scared and 5 <= i <= 11:
            p["wings"] = 25 + 10 * (i % 2)
            p["eye"] = "wide"
        return p
    return pose


def climb(i, n):
    return [{"bsy": 0.9, "by": 0.8, "leg": 6.4}, {"wings": 50, "by": -1, "legs": {"f": 20, "n": 26}}, {"wings": 64, "by": -0.8, "leg": 5.6},
            {"wings": 40, "by": -0.4, "legs": {"f": -8, "n": -4}}, {"bsy": 0.95, "by": 0.1}][i]


def curl(i, n):
    """Settled on a cushion: crouched, head tucked, eyes closed, no «z»."""
    ph = 2 * math.pi * i / n
    return {"pose": "crouch", "hx": -2.2, "hy": 3, "hrot": -12, "eye": "closed", "crest": -10, "bsy": 1 + 0.03 * math.sin(ph)}


def purr(i, n):
    """Being petted: crouched, eyes closed, crest up and swaying."""
    ph = 2 * math.pi * i / n
    return {"pose": "crouch", "hy": 1, "eye": "closed", "hrot": 6 * math.sin(ph), "crest": 14 + 8 * math.sin(2 * ph)}


ROWS = [
    ("idle", 16, 10, 5, True, 1, stand),
    ("idle", 16, 12, 2, False, 1, look),
    ("idle", 12, 12, 2, False, 1, call),
    ("idle", 12, 12, 1, False, 1, stretch),
    ("walk", 8, 12, 3, True, 1, walk(18, 0.6)),
    ("walk", 8, 18, 1, True, 2, walk(28, 0.9)),
    ("sit", 16, 8, 1, True, 1, crouch),
    ("sleep", 16, 6, 1, True, 1, sleep),
    ("drag", 8, 16, 1, True, 1, flap(True)),
    ("fall", 4, 16, 1, True, 1, flap(True)),
    ("land", 6, 20, 1, False, 1, land),
    ("eat", 12, 10, 1, True, 1, peck),
    ("peek", 16, 10, 2, False, 1, peek(False)),
    ("peek", 16, 10, 1, False, 1, peek(True)),
    ("fly", 8, 14, 3, True, 1, fly),
    ("fly", 8, 8, 1, True, 1.2, glide),
    ("climb", 5, 18, 1, False, 1, climb),
    ("curl", 16, 6, 1, True, 1, curl),
    ("pet", 12, 10, 1, True, 1, purr),
]


tero.defs = f'<clipPath id="wing"><path d="{WING}"/></clipPath><clipPath id="wingfar"><path d="{WING}"/></clipPath>'


def build(dest):
    """Writes tero.svg and returns its `contributes.pets` entry."""
    return [{"id": "tero", "name": {"es": "Tero", "en": "Southern lapwing"}, "diet": ["bug", "seed"], "sprite": "tero.svg", "frame": [W, H], "scale": 2, "speed": 30, "flies": True,
             "animations": cb.write_sheet(dest, "tero.svg", ROWS, tero)}]
