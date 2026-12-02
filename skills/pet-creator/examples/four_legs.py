#!/usr/bin/env python3
"""The four-legged built-in pets as live SVGs: cats (orange, black, cow), dog, fox, rabbit, capybara.

Flat geometric kittens and friends (the project author's own design): seen in profile, facing
right, head turned three-quarters toward the viewer; rounded-rect body and legs, a cream belly
and muzzle, markings clipped to the body, blush, and round ink strokes. Far legs are a shade
darker. Every species is the same rig (rig.py): tail, four legs, body, head with ears, eyes and
mouth. The poses are written for the cat and fitted to each body (leg length, body size, head
placement); a species changes its head, ears, tail, markings and palette, and the rabbit hops.
"""
import math
from types import SimpleNamespace

import rig
from rig import INK, LILAC, PINK, State, once, svg, wave

PARTS = {"rig": "rig", "tail": "part", "leg-bl": "part", "leg-fl": "part", "body": "part", "leg-br": "part", "leg-fr": "part",
         "head": "part", "ear-l": ("pivot", (-12, -20)), "ear-r": ("pivot", (22, -20)), "eyes": "offset", "mouth": ("scale", (14, 10))}

CAT = dict(body=(72, 44), legs=36, leg_w=(15, 16), head=(34, 27), head_at=(0, 0), ears="cat", tail="cat", muzzle="cat", whiskers=True,
           eyes=((2, 2), (23, 2)), eye_r=4.1, iris=None, marks=None, far=None, cream="#FFF2DC", inner=PINK, cheek=PINK, nose=PINK,
           ink=INK, line=INK, collar=LILAC, view=(-92, -156, 184, 162), speed=26, gait="walk",
           ear=None, sock=None, muzzle_fill=None, yuzu=False, swims=False)

SPECIES = {
    "cat-orange": {**CAT, "name": {"es": "Gato naranja", "en": "Orange cat"}, "diet": ["fish", "meat", "milk"],
                   "fur": "#FFA95E", "far": "#C97B5F", "marks": ("tabby", "#DF7A3B")},
    "cat-black": {**CAT, "name": {"es": "Gato negro", "en": "Black cat"}, "diet": ["fish", "meat", "milk"],
                  # Charcoal rather than black, so it reads on capy's dark background; yellow eyes.
                  "fur": "#4a4a57", "far": "#34343f", "cream": "#62626f", "inner": "#c98aa0", "cheek": "#d77c95", "nose": "#e39ab0",
                  "line": "#e6e3ee", "iris": "#f2d14b", "collar": "#ff8b7a", "eye_r": 4.6},
    "cat-cow": {**CAT, "name": {"es": "Gato vaca", "en": "Cow cat"}, "diet": ["fish", "meat", "milk"],
                "fur": "#f6f2ec", "far": "#d9d1c6", "cream": "#ffffff", "marks": ("patches", "#3b3a44"), "collar": "#7fb8e6"},
    "dog": {**CAT, "cheek": None, "name": {"es": "Perro", "en": "Dog"}, "diet": ["meat"], "speed": 30, "body": (76, 44), "legs": 38, "head": (33, 27),
            "ears": "floppy", "tail": "wag", "muzzle": "dog", "whiskers": False, "eyes": ((0, -1), (21, -1)), "eye_r": 4.4,
            "fur": "#E9B36F", "far": "#C08A52", "ear": "#9A5E36", "cream": "#FFF7EC", "nose": INK, "collar": "#E8615A", "marks": ("saddle", "#B8773F")},
    "fox": {**CAT, "cheek": None, "name": {"es": "Zorro", "en": "Fox"}, "diet": ["meat", "bug"], "speed": 30, "body": (72, 40), "legs": 38, "head": (32, 25),
            "ears": "fox", "tail": "bushy", "muzzle": "fox", "whiskers": True, "eyes": ((0, -1), (20, -1)), "eye_r": 4.3,
            "fur": "#F28B3C", "far": "#C66A2C", "cream": "#FFF6EA", "sock": "#5a3a33", "collar": None, "view": (-110, -156, 202, 162)},
    "rabbit": {**CAT, "name": {"es": "Conejo", "en": "Rabbit"}, "diet": ["plant"], "speed": 24, "body": (64, 46), "legs": 30, "head": (29, 25),
               "ears": "long", "tail": "puff", "muzzle": "rabbit", "whiskers": True, "eyes": ((0, 2), (21, 2)), "eye_r": 4.2,
               "fur": "#E6DCD3", "far": "#C6B9AE", "cream": "#ffffff", "inner": "#F7A8B4", "line": "#7a6560", "collar": None,
               "gait": "hop", "view": (-88, -182, 176, 188)},
    "capybara": {**CAT, "cheek": None, "name": {"es": "Capibara", "en": "Capybara"}, "diet": ["plant"], "speed": 22, "swims": True, "body": (90, 52), "legs": 28,
                 "head": (33, 28), "head_at": (8, 10), "ears": "round", "tail": None, "muzzle": "capybara", "whiskers": False,
                 "eyes": ((0, -7), (20, -7)), "eye_r": 3.9, "fur": "#C88E5B", "far": "#9C6A43", "cream": "#E6BD8F", "ear": "#8a5a38",
                 "muzzle_fill": "#E2B488", "collar": None, "yuzu": True, "view": (-104, -152, 212, 158)},
}


# --- Drawing ---------------------------------------------------------------------------------------

def eyes_svg(sp, kind):
    (x1, y1), (x2, y2) = sp.eyes
    r, ink = sp.eye_r, sp.ink
    out = []
    for x, y in ((x1, y1), (x2, y2)):
        if kind == "open":
            if sp.iris:
                out.append(f'<g class="blink"><circle cx="{x}" cy="{y}" r="{r}" fill="{sp.iris}"/><ellipse cx="{x + 0.3}" cy="{y}" rx="{r * 0.42:.2f}" ry="{r * 0.8:.2f}" fill="{ink}"/></g>')
            else:
                out.append(f'<circle class="blink" cx="{x}" cy="{y}" r="{r}" fill="{ink}"/>')
        elif kind == "down":
            out.append(f'<circle cx="{x + 0.5}" cy="{y + 2.5}" r="{r}" fill="{sp.iris or ink}"/>' + (f'<circle cx="{x + 0.8}" cy="{y + 3.5}" r="{r * 0.45:.2f}" fill="{ink}"/>' if sp.iris else ""))
        elif kind == "wide":
            out.append(f'<circle cx="{x}" cy="{y - 0.5}" r="{r * 1.3:.2f}" fill="{sp.iris or ink}"/>' + (f'<circle cx="{x}" cy="{y - 0.5}" r="{r * 0.55:.2f}" fill="{ink}"/>' if sp.iris else "")
                       + f'<circle cx="{x + r * 0.45:.2f}" cy="{y - r * 0.6:.2f}" r="{r * 0.42:.2f}" fill="#fff"/>')
        elif kind == "happy":
            out.append(f'<path d="M{x - 5} {y + 1.5} C{x - 3} {y - 4}, {x + 3} {y - 4}, {x + 5} {y + 1.5}" fill="none" stroke="{sp.line}" stroke-width="2.6" stroke-linecap="round"/>')
        else:
            out.append(f'<path d="M{x - 4.5} {y} C{x - 2.5} {y + 4}, {x + 2.5} {y + 4}, {x + 4.5} {y}" fill="none" stroke="{sp.line}" stroke-width="2.5" stroke-linecap="round"/>')
    return "".join(out)


def mouth_svg(sp, kind):
    mx, my = MOUTH_AT[sp.muzzle]
    if kind == "open":
        return (f'<path d="M{mx - 5.5} {my + 0.5} C{mx - 4.5} {my + 10}, {mx + 4.5} {my + 10}, {mx + 5.5} {my + 0.5} Z" fill="#8a3b44"/>'
                f'<path d="M{mx - 3.2} {my + 5.5} C{mx - 1.5} {my + 8.5}, {mx + 1.5} {my + 8.5}, {mx + 3.2} {my + 5.5} C{mx + 1.5} {my + 4}, {mx - 1.5} {my + 4}, {mx - 3.2} {my + 5.5} Z" fill="{PINK}"/>')
    w = (f'<path d="M{mx - 6.5} {my + 1.2} C{mx - 5.2} {my + 4.2}, {mx - 1.2} {my + 4.2}, {mx} {my + 1.2} C{mx + 1.2} {my + 4.2}, {mx + 5.2} {my + 4.2}, {mx + 6.5} {my + 1.2}" '
         f'fill="none" stroke="{sp.line}" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>')
    if kind == "tongue":
        return f'<path d="M{mx - 3.5} {my + 3} C{mx - 3.5} {my + 12}, {mx + 3.5} {my + 12}, {mx + 3.5} {my + 3} Z" fill="{PINK}"/>' + w
    return w


# Blush on each muzzle (x, y, rx), clear of the nose, mouth and whiskers: the fox's nose is at the
# tip where the cat's right cheek would be, the dog's mouth reaches it.
CHEEKS = {"cat": ((-5, 9, 6), (31, 9, 5.5)), "snout": ((-5, 9, 6), (31, 9, 5.5)), "dog": ((-7, 10, 5.5), (36, 15, 4)),
          "fox": ((-4, 10, 5), (18, 8, 4)), "rabbit": ((-5, 9, 6), (31, 9, 5.5)), "capybara": ((-5, 9, 6),)}

# Where the mouth sits on each muzzle (head coordinates); the "mouth" part scales about it.
MOUTH_AT = {"cat": (14, 10), "snout": (24, 12), "dog": (25, 12), "fox": (26, 13), "rabbit": (16, 12), "capybara": (32, 14)}


def ears_svg(sp):
    fur, inner, ear = sp.fur, sp.inner, sp.ear or sp.fur
    if sp.ears == "cat":
        return {"r": f'<path d="M10 -18 L21 -44 C23 -49, 29 -48, 30 -42 L31 -12 Z" fill="{fur}"/><path d="M14 -20 L21 -37 C22 -40, 26 -39, 26 -35 L26 -17 Z" fill="{inner}"/>',
                "l": f'<path d="M-24 -12 L-22 -43 C-22 -49, -16 -50, -12 -45 L5 -20 Z" fill="{fur}"/><path d="M-19 -16 L-18 -36 C-18 -39, -14 -40, -12 -37 L-2 -21 Z" fill="{inner}"/>'}
    if sp.ears == "floppy":
        return {"r": f'<path d="M20 -25 C34 -30, 47 -14, 45 4 C44 16, 34 18, 31 8 C28 -2, 22 -10, 20 -25 Z" fill="{ear}"/>',
                "l": f'<path d="M-14 -25 C-29 -28, -42 -14, -41 5 C-40 18, -30 20, -27 10 C-25 2, -21 -8, -12 -15 Z" fill="{ear}"/>'
                     f'<path d="M-20 -20 C-29 -19, -35 -9, -35 2 C-34 9, -31 11, -29 8" fill="none" stroke="#fff" stroke-opacity=".14" stroke-width="3" stroke-linecap="round"/>'}
    if sp.ears == "fox":
        return {"r": f'<path d="M12 -16 L25 -50 C27 -55, 33 -54, 33 -48 L34 -10 Z" fill="{fur}"/><path d="M17 -18 L26 -42 C27 -44, 30 -44, 30 -41 L30 -16 Z" fill="{sp.cream}"/>'
                     f'<path d="M25 -50 C27 -55, 33 -54, 33 -48 L33.4 -38 L23 -44 Z" fill="{sp.sock}"/>',
                "l": f'<path d="M-24 -8 L-25 -46 C-25 -52, -19 -53, -16 -49 L6 -18 Z" fill="{fur}"/><path d="M-19 -12 L-20 -40 C-20 -43, -17 -43, -15 -41 L0 -19 Z" fill="{sp.cream}"/>'
                     f'<path d="M-25 -46 C-25 -52, -19 -53, -16 -49 L-11 -42 L-24.6 -36 Z" fill="{sp.sock}"/>'}
    if sp.ears == "long":
        return {"r": f'<path d="M12 -16 C8 -46, 12 -70, 22 -73 C32 -74, 34 -48, 26 -14 Z" fill="{fur}"/><path d="M16 -20 C14 -44, 17 -62, 22 -64 C28 -64, 28 -44, 23 -20 Z" fill="{inner}"/>',
                "l": f'<path d="M-12 -14 C-20 -44, -16 -70, -6 -73 C4 -74, 8 -48, 4 -14 Z" fill="{fur}"/><path d="M-8 -18 C-14 -42, -11 -62, -6 -64 C0 -64, 1 -44, 0 -18 Z" fill="{inner}"/>'}
    return {"r": f'<circle cx="24" cy="-24" r="6" fill="{ear}"/>', "l": f'<circle cx="-12" cy="-25" r="6.5" fill="{ear}"/><circle cx="-12" cy="-24" r="3" fill="{sp.far}"/>'}


def head_svg(sp, look, g):
    rx, ry = sp.head
    ears = ears_svg(sp)
    marks = ""
    if sp.marks and sp.marks[0] == "tabby":
        marks = (f'<g fill="{sp.marks[1]}"><rect x="-3" y="-26" width="4.5" height="12" rx="2.25" transform="rotate(-8 -1 -20)"/><rect x="5.5" y="-27" width="5" height="15" rx="2.5"/>'
                 '<rect x="14.5" y="-25" width="4.5" height="12" rx="2.25" transform="rotate(8 16 -19)"/></g>')
    elif sp.marks and sp.marks[0] == "patches":
        marks = f'<g clip-path="url(#clip-head)"><path d="M-30 -30 C-10 -34, 4 -20, 0 -8 C-4 2, -20 6, -32 0 Z" fill="{sp.marks[1]}"/></g>'
    elif sp.marks and sp.marks[0] == "saddle":
        marks = f'<g clip-path="url(#clip-head)"><ellipse cx="28" cy="-12" rx="12" ry="10" fill="{sp.marks[1]}"/></g>'
    muzzle = {
        "cat": f'<path d="M14 -7 C20 -7, 30 6, 37 14 C30 22, 20 27, 9 27 C0 27, -9 23, -13 16 C-3 6, 7 -7, 14 -7 Z" fill="{sp.cream}"/>'
               f'<path d="M10.5 3.5 C10.5 2.5, 11.3 2, 12.5 2 L15.5 2 C16.7 2, 17.5 2.5, 17.5 3.5 L15 6.6 C14.4 7.3, 13.6 7.3, 13 6.6 Z" fill="{sp.nose}"/>',
        "snout": f'<ellipse cx="22" cy="12" rx="19" ry="13" fill="{sp.cream}"/><ellipse cx="24" cy="5" rx="6" ry="4.2" fill="{sp.nose}"/><ellipse cx="22.5" cy="3.8" rx="2" ry="1.1" fill="#fff" opacity=".5"/>',
        "fox": f'<g clip-path="url(#clip-head)"><path d="M-27 4 C-22 18, -6 26, 9 26 C22 26, 34 20, 40 12 C37 6, 30 4, 24 4 C19 -3, 11 -4, 5 1 C-3 -5, -16 -5, -27 4 Z" fill="{sp.cream}"/></g>'
               f'<ellipse cx="33" cy="9" rx="3.8" ry="3" fill="{INK}"/><ellipse cx="32" cy="8" rx="1.4" ry=".8" fill="#fff" opacity=".5"/>',
        "rabbit": f'<ellipse cx="11" cy="13" rx="8" ry="6.5" fill="{sp.cream}"/><ellipse cx="21" cy="13" rx="8" ry="6.5" fill="{sp.cream}"/>'
                  f'<path d="M13 6 L19 6 L16 9.5 Z" fill="{sp.nose}" stroke="{sp.nose}" stroke-width="2" stroke-linejoin="round"/>',
        "capybara": f'<rect x="8" y="-16" width="42" height="36" rx="18" fill="{sp.fur}"/><rect x="18" y="-5" width="33" height="27" rx="13.5" fill="{sp.muzzle_fill}"/>'
                    f'<ellipse cx="34" cy="-1" rx="9" ry="2.6" fill="#fff" opacity=".25"/>'
                    f'<ellipse cx="38" cy="4" rx="1.7" ry="2.4" fill="{INK}"/><ellipse cx="46" cy="4" rx="1.6" ry="2.3" fill="{INK}"/>',
        "dog": f'<path d="M10 -27 C14 -27, 15 -14, 17 -7 C29 -5, 43 3, 42 14 C41 24, 27 28, 14 27 C2 26, -7 22, -7 14 C-7 6, 1 -2, 5 -6 C7 -13, 6 -27, 10 -27 Z" fill="{sp.cream}"/>'
               f'<ellipse cx="25" cy="6" rx="6.4" ry="4.5" fill="{sp.nose}"/><ellipse cx="23.5" cy="4.6" rx="2.2" ry="1.2" fill="#fff" opacity=".55"/>',
    }[sp.muzzle]
    cheeks = "".join(f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{rx * 0.65:.1f}" fill="{sp.cheek}"/>' for x, y, rx in CHEEKS[sp.muzzle]) if sp.cheek else ""
    whiskers = (f'<g stroke="{sp.line}" stroke-width="2.2" stroke-linecap="round"><line x1="-22" y1="6" x2="-12" y2="7.5"/><line x1="-21" y1="13.5" x2="-11.5" y2="11.5"/>'
                + ("" if sp.muzzle == "fox" else '<line x1="44" y1="6" x2="35" y2="7.5"/><line x1="43" y1="13.5" x2="34.5" y2="11.5"/>') + '</g>') if sp.whiskers else ""
    yuzu = (f'<g transform="translate(6 -27)"><circle r="7" fill="#f39a2c"/><circle cx="-2.4" cy="-2.4" r="2" fill="#fff" opacity=".45"/>'
            '<path d="M1 -6 C4 -12, 11 -12, 12 -9 C9 -5, 4 -5, 1 -6 Z" fill="#7cc35a"/></g>') if sp.yuzu else ""
    # Floppy ears hang over the side of the head; the others stand behind it.
    front = sp.ears == "floppy"
    return (g("ear-r", ears["r"]) + ("" if front else g("ear-l", ears["l"])) + f'<ellipse cx="6" cy="0" rx="{rx}" ry="{ry}" fill="{sp.fur}"/>' + marks + muzzle
            + (g("ear-l", ears["l"]) if front else "") + cheeks
            + g("eyes", eyes_svg(sp, look.get("eyes", "open"))) + g("mouth", mouth_svg(sp, look.get("mouth", "closed"))) + whiskers + yuzu)


def tail_svg(sp):
    fur = sp.fur
    if sp.tail == "cat":
        path = ("M-2 5 C-20 4, -34 -8, -32 -26 C-30 -38, -38 -46, -28 -54 C-20 -60, -12 -53, -15 -43 "
                "C-17 -34, -20 -25, -16 -14 C-13 -6, -6 -4, 2 -2 Z")
        marks = ""
        if sp.marks and sp.marks[0] == "tabby":
            marks = (f'<g clip-path="url(#clip-tail)" fill="{sp.marks[1]}"><rect x="-40" y="-44" width="30" height="7" rx="3.5" transform="rotate(-14 -25 -40)"/>'
                     '<rect x="-40" y="-24" width="30" height="7" rx="3.5" transform="rotate(8 -25 -20)"/><rect x="-34" y="-6" width="28" height="7" rx="3.5" transform="rotate(24 -20 -2)"/></g>')
        elif sp.marks and sp.marks[0] == "patches":
            marks = f'<g clip-path="url(#clip-tail)"><rect x="-40" y="-62" width="34" height="20" fill="{sp.marks[1]}"/></g>'
        return path, f'<path d="{path}" fill="{fur}"/>{marks}'
    if sp.tail == "wag":
        path = "M2 2 C-10 2, -22 -8, -22 -24 C-22 -34, -12 -38, -8 -30 C-6 -24, -12 -18, -8 -10 C-5 -5, 0 -5, 4 -4 Z"
        return path, f'<path d="{path}" fill="{fur}"/><g clip-path="url(#clip-tail)"><circle cx="-16" cy="-32" r="8" fill="{sp.cream}"/></g>'
    if sp.tail == "bushy":
        path = "M4 4 C-16 8, -44 2, -56 -18 C-62 -30, -56 -44, -44 -42 C-32 -40, -26 -22, -10 -12 C-4 -8, 2 -6, 6 -2 Z"
        return path, f'<path d="{path}" fill="{fur}"/><g clip-path="url(#clip-tail)"><circle cx="-52" cy="-36" r="14" fill="{sp.cream}"/></g>'
    if sp.tail == "puff":
        return "M0 0 Z", f'<circle cx="-4" cy="-4" r="11" fill="{sp.cream}"/><circle cx="-1" cy="-7" r="4" fill="#fff" opacity=".7"/>'
    return "M0 0 Z", ""


def leg_svg(sp, part):
    near = part in ("leg-br", "leg-fr")
    w = sp.leg_w[1] if near else sp.leg_w[0]
    fill = sp.fur if near else sp.far
    out = f'<rect x="{-w / 2}" y="-4" width="{w}" height="{sp.legs}" rx="{w / 2}" fill="{fill}"/>'
    if sp.sock:
        out += f'<rect x="{-w / 2}" y="{sp.legs * 0.45:.1f}" width="{w}" height="{sp.legs * 0.55 - 4:.1f}" rx="{w / 2}" fill="{sp.sock}" opacity="{1 if near else 0.85}"/>'
    if sp.gait == "hop" and part in ("leg-br", "leg-bl"):
        out += f'<ellipse cx="{w * 0.35:.1f}" cy="{sp.legs - 6}" rx="{w * 0.9:.1f}" ry="{w * 0.42:.1f}" fill="{fill}"/>'
    return out


def body_svg(sp):
    bw, bh = sp.body
    x, y = -bw / 2, -bh / 2
    s = bw / 72
    inner = (f'<ellipse cx="{4 * s:.1f}" cy="{bh / 2 - 1}" rx="{30 * s:.1f}" ry="13" fill="{sp.cream}"/>'
             f'<ellipse cx="{bw / 2 - 7}" cy="4" rx="14" ry="{bh * 0.41:.1f}" fill="{sp.cream}"/>')
    if sp.marks and sp.marks[0] == "tabby":
        inner += (f'<g fill="{sp.marks[1]}"><rect x="-20" y="-26" width="7" height="19" rx="3.5" transform="rotate(-6 -16 -16)"/><rect x="-7" y="-26" width="7.5" height="22" rx="3.75"/>'
                  '<rect x="6" y="-26" width="7" height="18" rx="3.5" transform="rotate(6 9 -16)"/></g>')
    elif sp.marks and sp.marks[0] == "patches":
        inner += f'<g fill="{sp.marks[1]}"><ellipse cx="-16" cy="-10" rx="15" ry="11"/><ellipse cx="14" cy="-16" rx="9" ry="7"/></g>'
    elif sp.marks and sp.marks[0] == "saddle":
        inner += f'<ellipse cx="-6" cy="{-bh / 2 + 2}" rx="{bw * 0.36:.1f}" ry="{bh * 0.38:.1f}" fill="{sp.marks[1]}"/>'
    collar = ""
    if sp.collar:
        dx = bw / 2 - 36
        collar = (f'<g transform="translate({dx} 0)"><path d="M18 -16 C25 -6, 32 -1, 37 -1 C39 -1, 40 5, 35 7 C27 8, 18 0, 12 -10 C11 -13, 15 -18, 18 -16 Z" fill="{sp.collar}"/>'
                  + (f'<circle cx="32" cy="8" r="3.6" fill="#f2c14b"/>' if sp.muzzle in ("snout", "dog") else "") + "</g>")
    # Shoulder and haunch under the rounded ends, where the legs join: without them the outer half
    # of an end leg sticks out below the body's curve and looks detached when it swings.
    joints = "".join(f'<ellipse cx="{cx * s:.1f}" cy="{bh / 2 - 9}" rx="{14 * s:.1f}" ry="11" fill="{sp.fur}"/>' for cx in (21, -25))
    return (joints + f'<rect x="{x}" y="{y}" width="{bw}" height="{bh}" rx="{bh / 2}" fill="{sp.fur}"/>'
            f'<g clip-path="url(#clip-body)">{inner}</g>{collar}')


def make(key):
    """The species namespace rig.svg() needs: PARTS, VIEW, draw(first, look), plus its drawing data."""
    sp = SimpleNamespace(**{**SPECIES[key], "key": key})
    # The mouth opens and closes about its own centre: about the cat's, a mouth further forward
    # (dog, fox, capybara) slid back under the eye while it shrank.
    sp.PARTS, sp.VIEW = PARTS | {"mouth": ("scale", MOUTH_AT[sp.muzzle])}, sp.view

    def draw(first, look):
        def g(part, inner):
            return f'<g id="{part}" transform="{first[part]}">{inner}</g>'
        bw, bh = sp.body
        tail_path, tail = tail_svg(sp)
        # Every leg goes behind the body, which hides its rounded top: drawn in front, the top of a
        # near leg showed as a seam across the belly. Far legs are darker, so the sides still read.
        # Lying down the legs fold flat under the body, so the near ones go in front as tucked paws.
        far = g("leg-bl", leg_svg(sp, "leg-bl")) + g("leg-fl", leg_svg(sp, "leg-fl"))
        near = g("leg-br", leg_svg(sp, "leg-br")) + g("leg-fr", leg_svg(sp, "leg-fr"))
        legs_body = far + g("body", body_svg(sp)) + near if look.get("legs_front") else far + near + g("body", body_svg(sp))
        tail = g("tail", tail)
        rx, ry = sp.head
        defs = (f'<defs><clipPath id="clip-body"><rect x="{-bw / 2}" y="{-bh / 2}" width="{bw}" height="{bh}" rx="{bh / 2}"/></clipPath>'
                f'<clipPath id="clip-tail"><path d="{tail_path}"/></clipPath><clipPath id="clip-head"><ellipse cx="6" cy="0" rx="{rx}" ry="{ry}"/></clipPath></defs>')
        return defs + g("rig", (legs_body + tail if look.get("tail_front") else tail + legs_body) + g("head", head_svg(sp, look, g)))
    sp.draw = draw
    return sp


# --- Poses (written for the cat, fitted to each body) ----------------------------------------------

def pose(**parts):
    p = {"rig": (0, 1, 1), "ear-l": (0,), "ear-r": (0,), "eyes": (0, 0), "mouth": (1, 1)}
    p.update({k.replace("_", "-"): v for k, v in parts.items()})
    return p


def fit(sp, p, lying=False):
    """Moves a cat pose onto `sp`'s body: legs spread with the body, shorter legs lower everything."""
    s = sp.body[0] / 72
    drop = 0 if lying else 36 - sp.legs
    lift = (sp.body[1] - 44) / 2 if lying else 0
    hx, hy = sp.head_at
    out = dict(p)
    for leg in ("leg-fl", "leg-fr", "leg-bl", "leg-br"):
        x, y, r = p[leg]
        out[leg] = (x * s, y + drop, r)
    bx, by, br, *bs = p["body"]
    out["body"] = (bx, by + drop - lift, br, *bs)
    x, y, r = p["head"]
    out["head"] = (x + (s - 1) * 30 + hx, y + drop - lift + hy, r)
    x, y, r = p["tail"]
    out["tail"] = (x * s, y + drop - lift, r)
    return out


def sitting(breath=0.0, tail=0.0, ear=0.0, head=(0, 0, 0)):
    b = breath
    return pose(body=(-2, -44 + b * 1.2, -28, 0.94 + b * 0.015, 1.04 - b * 0.015), head=(16 + head[0], -82 + b * 1.6 + head[1], b * 1.5 + head[2]),
                tail=(-28, -22, tail), leg_fl=(22, -31, 4), leg_fr=(11, -30, 2), leg_bl=(-12, -18, -58), leg_br=(-21, -16, -62), ear_r=(ear,))


def standing(bob=0.0, swing=0.0, lift=(0.0, 0.0), tail=-4.0):
    return pose(body=(0, -46 + bob, swing / 10, 1.02, 0.98), head=(34, -66 + bob * 1.15, -swing / 11), tail=(-34, -50 + bob, tail),
                ear_l=(bob * 0.8,), ear_r=(bob * 0.8,), leg_fr=(18, -28 - lift[0], swing), leg_bl=(-22, -28 - lift[0], swing),
                leg_fl=(24, -28 - lift[1], -swing), leg_br=(-28, -28 - lift[1], -swing))


def walking(t, period, amp=24.0, bob_amp=4.2, step=5.0):
    p = 2 * math.pi * t / period
    s, c = math.sin(p), math.cos(p)
    return standing(-abs(c) * bob_amp, s * amp, (max(0, -c) * step, max(0, c) * step), math.sin(p / 2) * 14 - 4)


def running(t, period):
    p = 2 * math.pi * t / period
    s, c = math.sin(p), math.cos(p)
    bob = -abs(c) * 7.5
    return pose(body=(2, -48 + bob, 9 + s * 4.5, 1.08, 0.92), head=(39, -64 + bob * 1.1, 5 - s * 3), tail=(-34, -54 + bob, -22 + s * 10),
                leg_fr=(20, -28 + max(0, -c) * -8, s * 38), leg_fl=(26, -28 + max(0, -c) * -8, s * 34 - 6),
                leg_br=(-26, -28 + max(0, c) * -8, -s * 38), leg_bl=(-20, -28 + max(0, c) * -8, -s * 34 + 6), ear_l=(-10 + bob,), ear_r=(-10 + bob,))


def hopping(t, period, height=16.0):
    """A rabbit's hop: crouch, push with the back legs, front legs reach, land."""
    u = (t / period) % 1
    up = math.sin(math.pi * u) if u < 1 else 0
    air = max(0.0, up)
    p = standing(tail=-4)
    p["rig"] = (-air * height, 1 - 0.06 * (1 - air), 1 + 0.08 * air - 0.08 * (1 - air))
    p["body"] = (0, -46, -10 * air + 4 * (1 - air), 1.02, 0.98)
    p["head"] = (34, -66 - 2 * air, -6 * air)
    p["leg-fr"], p["leg-fl"] = (18, -30, -38 * air), (24, -30, -30 * air)
    p["leg-br"], p["leg-bl"] = (-28, -28, 40 * air), (-22, -28, 34 * air)
    p["ear-l"] = p["ear-r"] = (8 * air,)
    return p


def airborne(rising, rig_y=0.0, spread=0.0):
    tilt = -14 if rising else 12
    return pose(rig=(rig_y, 1, 1), body=(0, -50, tilt, 1.04, 0.96), head=(33, -70 + (-4 if rising else 3), tilt * 0.6), tail=(-34, -50, -32 if rising else 18),
                leg_fr=(19, -30, (-36 if rising else 26) - spread), leg_fl=(24, -30, (-42 if rising else 20) - spread),
                leg_br=(-26, -30, (38 if rising else -24) + spread), leg_bl=(-20, -30, (32 if rising else -20) + spread),
                ear_l=(-8 if rising else 10,), ear_r=(-8 if rising else 10,))


def lying(breath, head=(26, -31, 18), tail=(-32, -20, -72)):
    b = breath
    tx, ty, tr = tail
    return pose(body=(-4, -26 + b * 1.3, 4, 1.08 + b * 0.025, 0.86 - b * 0.025), head=(head[0], head[1] + b * 1.2, head[2]), tail=(tx, ty, tr + b * 4),
                # Front paws stretched forward along the floor, out past the chin; back legs tucked
                # along the belly with the feet showing behind.
                leg_fl=(22, -9, -84), leg_fr=(12, -8, -88), leg_bl=(-14, -12, 72), leg_br=(-20, -10, 76), ear_l=(8,), ear_r=(8,))


# --- States ----------------------------------------------------------------------------------------

def states(sp):
    F = lambda p, lying=False: fit(sp, p, lying)  # noqa: E731
    V = sp.view
    hx, hy = fit(sp, sitting())["head"][:2]
    top = hy - sp.head[1]                                 # top of the head when sitting
    sx, sy = fit(sp, standing())["head"][:2]
    lx, ly = fit(sp, lying(0), True)["head"][:2]
    floppy = sp.ears in ("floppy",)
    S = lambda name, fn, d, loop=True, w=1, speed=1, **kw: State(name, d, svg(sp, fn, d, loop, **kw), loop, w, speed)  # noqa: E731
    tail_wag = 2.2 if sp.tail == "wag" else 1

    sat = F(sitting())
    looking_l = F(sitting(head=(-2, 0, -10))) | {"eyes": (-2.5, 0)}
    looking_r = F(sitting(head=(3, -2, 9))) | {"eyes": (3, -1)}
    shut = sat | {"mouth": (0.2, 0.1)}
    yawning = F(sitting(head=(-2, -4, -12))) | {"mouth": (1.1, 1.2), "ear-l": (-12,), "ear-r": (-12,)}
    meowing = F(sitting(head=(1, -4, -8))) | {"mouth": (0.9, 1)}
    s = {}
    s["idle"] = [
        S("idle", lambda t: F(sitting(wave(t, 4.8, 2), wave(t, 4.8, 2, 1.0) * 14 * tail_wag, 0 if floppy else (10 if 0.86 < t / 4.8 < 0.93 else 0))), 4.8, w=5),
        S("look", once((0, sat), (0.2, looking_l), (0.42, looking_l), (0.62, looking_r), (0.84, looking_r), (1, sat)), 3.0, False, 2),
        S("yawn", once((0, shut), (0.35, yawning), (0.65, yawning), (1, shut)), 2.4, False, look={"eyes": "closed", "mouth": "open"}),
    ]
    s["sit"] = [
        S("sit", lambda t: F(sitting(wave(t, 6.0, 2), wave(t, 6.0) * 8 * tail_wag)), 6.0, w=3),
        S("meow", once((0, shut), (0.3, meowing), (0.6, meowing), (1, shut)), 1.6, False, look={"eyes": "happy", "mouth": "open"},
          fx=(rig.notes(hx + 32, top - 6, 1.6),)),
    ]
    if sp.gait == "hop":
        s["walk"] = [S("walk", lambda t: F(hopping(t, 0.55)), 0.55, w=3), S("trot", lambda t: F(hopping(t, 0.42, 22)), 0.42, speed=2.2)]
    else:
        s["walk"] = [S("walk", lambda t: F(walking(t, 0.66)), 1.32, w=3), S("trot", lambda t: F(running(t, 0.433)), 0.866, speed=2.2)]
    lie_tail = (-32, -24, -56) if sp.tail == "bushy" else (-32, -20, -72)
    s["sleep"] = [S("sleep", lambda t: F(lying(wave(t, 4.2), tail=lie_tail), True), 4.2, look={"eyes": "closed", "legs_front": True}, fx=(rig.zzz(lx + 22, ly - 30),))]
    curled = lambda t: F(lying(wave(t, 4.6), head=(22, -34, 10), tail=(-30, -8, 108)), True) | {"ear-l": (12,), "ear-r": (12,)}  # noqa: E731
    s["curl"] = [S("curl", curled, 4.6, look={"eyes": "closed", "legs_front": True, "tail_front": sp.tail in ("cat", "bushy")}, fx=(rig.zzz(lx + 18, ly - 32),))]
    happy_mouth = "tongue" if sp.muzzle in ("snout", "dog") else "closed"
    s["pet"] = [S("pet", lambda t: F(sitting(0, wave(t, 0.7, 2) * 22 * tail_wag, wave(t, 0.7, 2) * 10, (0, 0, wave(t, 0.7) * 6)))
                  | {"rig": (-abs(wave(t, 0.7)) * 8, 1, 1), "leg-fl": (22 * sp.body[0] / 72, -34 + 36 - sp.legs, -10), "leg-fr": (12 * sp.body[0] / 72, -33 + 36 - sp.legs, -14),
                     "ear-l": (-wave(t, 0.7, 2) * 10,)}, 0.7, look={"eyes": "happy", "mouth": happy_mouth}, fx=(rig.hearts(hx + 6, top - 4, sp.fur),))]
    # Long ears lie back when the head goes down, so they stay inside the frame.
    ears_back = {"ear-l": (-30,), "ear-r": (-30,)} if sp.ears == "long" else {}
    eat = F(standing(tail=4) | {"body": (0, -42, 10, 1.03, 0.97), "head": (40, -42 - sp.head_at[1], 26)}) | ears_back
    ex, ey, _ = eat["head"]
    s["eat"] = [S("eat", lambda t: eat | {"head": (ex, ey + abs(wave(t, 0.9)) * 3, 26 + wave(t, 0.9, 2) * 2), "tail": (eat["tail"][0], eat["tail"][1], wave(t, 0.9) * 8 * tail_wag + 4),
                                          "mouth": (0.7, 0.35 + 0.35 * abs(wave(t, 0.9)))},
                  0.9, look={"eyes": "happy", "mouth": "open"}, fx=(rig.crumbs(ex + 6),))]

    def dangle(t):
        w, q = wave(t, 0.9), wave(t, 0.9, 2)
        return F(pose(body=(0, -58, -22 + w * 5, 0.98, 1.04), head=(26, -92, -10 + w * 4), tail=(-30, -46, -104 + w * 8),
                      leg_fr=(14, -46, 18 + q * 10), leg_fl=(22, -50, 10 - q * 10), leg_br=(-26, -32, 6 - q * 8), leg_bl=(-18, -36, -4 + q * 8),
                      ear_l=(-16,), ear_r=(-16,)))
    s["drag"] = [S("drag", dangle, 0.9, look={"eyes": "wide"})]
    s["fall"] = [S("fall", lambda t: F(airborne(False, spread=50 + wave(t, 0.4) * 8) | {"ear-l": (16,), "ear-r": (16,), "tail": (-34, -50, -50 + wave(t, 0.4) * 10)}),
                   0.4, look={"eyes": "wide"})]
    stand = F(standing())
    s["land"] = [S("land", once((0, stand | {"rig": (0, 1.18, 0.82)}), (0.45, stand | {"rig": (0, 0.95, 1.06)}), (1, stand)), 0.35, False,
                   look={"eyes": "closed"}, fx=(rig.dust(-sp.body[0] * 0.55, sp.body[0] * 0.55, 0.35),))]
    s["climb"] = [S("climb", once((0, stand | {"rig": (0, 1.12, 0.85)}), (0.4, F(airborne(True, -18))), (0.75, F(airborne(False, -6))), (1, stand)), 0.35, False)]
    lean = stand | {"body": (4, stand["body"][1] + 2, 10, 1.02, 0.98), "head": (sx + 10, sy + 10 - sp.head_at[1] / 2, 28), "tail": (stand["tail"][0], stand["tail"][1] + 2, 10)} | ears_back
    back = stand | {"body": (-4, stand["body"][1], -10, 1.02, 0.98), "head": (sx - 6, sy - 8, -12), "tail": (stand["tail"][0], stand["tail"][1] - 2, -64),
                    "ear-l": (-18,), "ear-r": (-18,)}
    s["peek"] = [
        S("peek", once((0, stand), (0.3, lean), (0.75, lean), (1, stand)), 1.6, False, 2, look={"eyes": "down"}),
        S("peek-scared", once((0, stand), (0.25, lean), (0.45, back), (0.8, back), (1, stand)), 1.6, False, look={"eyes": "wide"},
          fx=(rig.drop(sx + 14, sy - sp.head[1] - 18, 1.6),)),
    ]
    line = rig.waterline(V)

    # Every pet can end up in water (a non-swimmer swims back to the shore).
    def paddle(t):
        p = walking(t, 0.7, amp=40, bob_amp=0, step=0) | {"body": (0, -46, -6 + wave(t, 1.4) * 2, 1.02, 0.98), "head": (36, -68, -8 + wave(t, 1.4) * 2),
                                                          "tail": (-34, -48, -34 + wave(t, 1.4) * 8)}
        return F(p) | {"rig": (-14 + wave(t, 1.4) * 2, 1, 1)}
    s["swim"] = [S("swim", paddle, 1.4, fx=(rig.ripples(V[0] + 36, V[0] + V[2] - 30, line, 1.4),))]
    return s


def build(dest, key):
    sp = make(key)
    entry = {"id": key, "name": sp.name, "diet": sp.diet, "frame": rig.frame_of(sp.view), "speed": sp.speed}
    if sp.swims:
        entry["swims"] = True
    return rig.build(dest, key, entry, states(sp))
