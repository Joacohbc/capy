#!/usr/bin/env python3
"""The built-in birds as live SVGs: tero (southern lapwing, flies), duckling and penguin (swim).

Same flat kawaii style as four_legs.py (the project author's own design): a round body seen in
profile facing right, a round head turned three-quarters toward the viewer, a beak whose lower
half opens, two wings that fold along the body or flap, and two legs. One rig (rig.py) with poses
written once and fitted to each bird's size (leg length, body and head radii).
"""
import math
from types import SimpleNamespace

import rig
from rig import INK, PINK, State, once, svg, wave

PARTS = {"rig": "rig", "wing-far": "part", "leg-far": "part", "tail": "part", "body": "part", "leg-near": "part",
         "head": "part", "wing-near": "part", "eyes": "offset", "beak": ("pivot", (14, 4))}

SPECIES = {
    "tero": dict(name={"es": "Tero", "en": "Southern lapwing"}, diet=["bug", "seed"], speed=30, flies=True, swims=False,
                 body=(27, 21), legs=26, head=17, view=(-64, -120, 128, 126), legs_kind="thin",
                 back="#A89A8C", far="#8C7F72", belly="#FFF8EE", wing="#958878", patch="#7E8E68", head_fill="#BDB3A8",
                 mask="#3a3943", beak="#EC7468", tip=INK, foot="#E98A93", eye_ring="#EC7468", crest=True, cheek=None),
    "duck": dict(name={"es": "Patito", "en": "Duckling"}, diet=["plant", "seed", "bug"], speed=22, flies=False, swims=True,
                 body=(29, 23), legs=11, head=18, view=(-62, -104, 124, 110), legs_kind="webbed",
                 back="#FFD86B", far="#EDB84B", belly="#FFEBAD", wing="#F6C651", patch=None, head_fill="#FFD86B",
                 mask=None, beak="#FF9A3C", tip=None, foot="#FF9A3C", eye_ring=None, crest=False, cheek=None, tuft=True),
    "penguin": dict(name={"es": "Pingüino", "en": "Penguin"}, diet=["fish"], speed=18, flies=False, swims=True,
                    body=(27, 30), legs=4, head=19, view=(-58, -110, 116, 116), legs_kind="feet",
                    # Slate blue rather than black, so it reads on capy's dark background.
                    back="#4B5878", far="#36405A", belly="#FFFFFF", wing="#5A6890", patch=None, head_fill="#4B5878",
                    mask="face", eyes_at=((-4, -1), (9, -1)), beak="#FF9A3C", tip=None, foot="#FF9A3C", eye_ring=None, crest=False, cheek=None, flipper=True),
}


# --- Drawing ---------------------------------------------------------------------------------------

def eyes_svg(sp, kind):
    r = sp.head
    out = []
    for x, y in getattr(sp, "eyes_at", None) or ((-1, -2), (r * 0.62, -2)):
        if kind == "open":
            # A thin ring round a big pupil with a highlight: a thick red ring read as a red iris, and
            # the tero looked fierce.
            ring = f'<circle cx="{x}" cy="{y}" r="4.6" fill="{sp.eye_ring}"/>' if sp.eye_ring else ""
            shine = f'<circle cx="{x + 1.2}" cy="{y - 1.3}" r="1.1" fill="#fff"/>' if sp.eye_ring else ""
            out.append(f'<g class="blink">{ring}<circle cx="{x}" cy="{y}" r="{3.7 if sp.eye_ring else 3.6}" fill="{INK}"/>{shine}</g>')
        elif kind == "down":
            out.append(f'<circle cx="{x + 0.5}" cy="{y + 2}" r="3.6" fill="{INK}"/>')
        elif kind == "wide":
            out.append(f'<circle cx="{x}" cy="{y}" r="4.8" fill="{INK}"/><circle cx="{x + 1.6}" cy="{y - 1.8}" r="1.7" fill="#fff"/>')
        elif kind == "happy":
            out.append(f'<path d="M{x - 4} {y + 1.5} C{x - 2.5} {y - 3}, {x + 2.5} {y - 3}, {x + 4} {y + 1.5}" fill="none" stroke="{INK}" stroke-width="2.4" stroke-linecap="round"/>')
        else:
            out.append(f'<path d="M{x - 4} {y} C{x - 2} {y + 3.5}, {x + 2} {y + 3.5}, {x + 4} {y}" fill="none" stroke="{INK}" stroke-width="2.3" stroke-linecap="round"/>')
    return "".join(out)


def head_svg(sp, look, g):
    r = sp.head
    crest = (f'<path d="M-4 {-r + 3} C-12 {-r - 8}, -26 {-r - 10}, -34 {-r - 4} C-24 {-r - 4}, -14 {-r + 1}, -6 {-r + 8} Z" fill="{sp.mask}"/>'
             f'<path d="M-6 {-r + 5} C-14 {-r - 2}, -22 {-r - 2}, -27 {-r + 1} C-20 {-r + 1}, -13 {-r + 4}, -8 {-r + 9} Z" fill="{sp.mask}"/>') if sp.crest else ""
    tuft = (f'<path d="M0 {-r + 2} C-2 {-r - 8}, 4 {-r - 10}, 4 {-r - 4} C6 {-r - 10}, 12 {-r - 8}, 8 {-r + 2} Z" fill="{sp.head_fill}"/>') if getattr(sp, "tuft", False) else ""
    base = f'<circle cx="0" cy="0" r="{r}" fill="{sp.head_fill}"/>'
    mask = ""
    if sp.mask == "face":
        # A heart-shaped white face: one lobe round each eye, meeting under the beak.
        mask = (f'<g clip-path="url(#clip-head)" fill="{sp.belly}"><circle cx="{-r * 0.18:.1f}" cy="{r * 0.02:.1f}" r="{r * 0.44:.1f}"/>'
                f'<circle cx="{r * 0.46:.1f}" cy="{r * 0.02:.1f}" r="{r * 0.44:.1f}"/><ellipse cx="{r * 0.14:.1f}" cy="{r * 0.5:.1f}" rx="{r * 0.58:.1f}" ry="{r * 0.5:.1f}"/></g>')
    elif sp.mask:
        # A black cap over the forehead and a black bib under the beak, white cheeks between.
        mask = (f'<g clip-path="url(#clip-head)"><ellipse cx="{r * 0.25:.1f}" cy="{-r * 0.82:.1f}" rx="{r * 0.95:.1f}" ry="{r * 0.5:.1f}" fill="{sp.mask}"/>'
                f'<ellipse cx="{r * 0.6:.1f}" cy="{r * 0.95:.1f}" rx="{r * 0.6:.1f}" ry="{r * 0.42:.1f}" fill="{sp.mask}"/>'
                f'<ellipse cx="{-r * 0.55:.1f}" cy="{r * 0.35:.1f}" rx="{r * 0.4:.1f}" ry="{r * 0.3:.1f}" fill="#fff" opacity=".85"/></g>')
    (c1, _), (c2, _) = getattr(sp, "eyes_at", None) or ((-r * 0.45 + 4, 0), (r * 0.78 - 5, 0))
    cheeks = (f'<ellipse cx="{c1 - 4:.1f}" cy="{r * 0.35:.1f}" rx="4.6" ry="3" fill="{sp.cheek}"/>' + ("" if sp.crest else f'<ellipse cx="{c2 + 5:.1f}" cy="{r * 0.35:.1f}" rx="3.6" ry="2.6" fill="{sp.cheek}"/>')) if sp.cheek else ""
    bx = r * 0.78
    if sp.legs_kind == "webbed":
        upper = f'<path d="M{bx - 6:.1f} -1 C{bx + 4:.1f} -4, {bx + 15:.1f} -1, {bx + 13:.1f} 4 C{bx + 6:.1f} 6, {bx - 2:.1f} 6, {bx - 6:.1f} 4 Z" fill="{sp.beak}"/>'
        lower = f'<path d="M{bx - 5:.1f} 4 C{bx + 2:.1f} 5.5, {bx + 9:.1f} 6, {bx + 11:.1f} 5 C{bx + 6:.1f} 9.5, {bx - 1:.1f} 9.5, {bx - 5:.1f} 7 Z" fill="#E9852E"/>'
    else:
        length = 11 if sp.crest else 9
        upper = f'<path d="M{bx - 4:.1f} -2 L{bx + length:.1f} 2.5 L{bx - 4:.1f} 5 Z" fill="{sp.beak}" stroke="{sp.beak}" stroke-width="2" stroke-linejoin="round"/>'
        if sp.tip:
            upper += f'<path d="M{bx + length - 6:.1f} 0.6 L{bx + length:.1f} 2.5 L{bx + length - 6:.1f} 4 Z" fill="{sp.tip}" stroke="{sp.tip}" stroke-width="2" stroke-linejoin="round"/>'
        lower = f'<path d="M{bx - 3:.1f} 4 L{bx + length - 3:.1f} 4.5 L{bx - 3:.1f} 7.5 Z" fill="{sp.beak}" stroke="{sp.beak}" stroke-width="1.6" stroke-linejoin="round" opacity=".9"/>'
    return crest + tuft + base + mask + cheeks + g("beak", lower) + upper + g("eyes", eyes_svg(sp, look.get("eyes", "open")))


def wing_svg(sp, far):
    fill = sp.far if far else sp.wing
    if getattr(sp, "flipper", False):
        return f'<path d="M0 -3 C11 4, 13 28, 4 40 C-5 34, -10 14, -5 -1 Z" fill="{fill}"/>'
    rx, ry = sp.body
    w = rx * 1.25
    patch = f'<path d="M0 0 C-6 -2, -14 -1, -16 4 C-10 7, -4 6, 0 4 Z" fill="{sp.patch}"/>' if sp.patch and not far else ""
    return (f'<path d="M2 -2 C-8 -6, -{w:.1f} -2, -{w + 6:.1f} 12 C-{w * 0.7:.1f} 18, -8 16, 2 6 Z" fill="{fill}"/>' + patch)


def body_svg(sp):
    rx, ry = sp.body
    return (f'<ellipse cx="0" cy="0" rx="{rx}" ry="{ry}" fill="{sp.back}"/>'
            f'<g clip-path="url(#clip-body)"><ellipse cx="{rx * 0.3:.1f}" cy="{ry * 0.45:.1f}" rx="{rx * 0.85:.1f}" ry="{ry * 0.75:.1f}" fill="{sp.belly}"/>'
            + (f'<ellipse cx="{rx * 0.75:.1f}" cy="{-ry * 0.25:.1f}" rx="{rx * 0.42:.1f}" ry="{ry * 0.55:.1f}" fill="{sp.mask}"/>' if sp.crest else "")
            + "</g>")


def leg_svg(sp, far):
    foot = sp.foot if not far else _shade(sp.foot)
    L = sp.legs
    if sp.legs_kind == "thin":
        return (f'<rect x="-2.2" y="0" width="4.4" height="{L}" rx="2.2" fill="{foot}"/>'
                f'<path d="M-2 {L - 1} L9 {L - 1}" stroke="{foot}" stroke-width="3.6" stroke-linecap="round"/>')
    if sp.legs_kind == "webbed":
        return (f'<rect x="-2.6" y="0" width="5.2" height="{L}" rx="2.6" fill="{foot}"/>'
                f'<path d="M-4 {L - 2} L13 {L - 3} L11 {L + 2} L-3 {L + 2} Z" fill="{foot}" stroke="{foot}" stroke-width="2" stroke-linejoin="round"/>')
    return f'<ellipse cx="5" cy="{L - 1}" rx="10" ry="4.6" fill="{foot}"/>'


def _shade(color):
    r, g_, b = (int(color[i:i + 2], 16) for i in (1, 3, 5))
    return "#%02x%02x%02x" % (int(r * 0.82), int(g_ * 0.82), int(b * 0.82))


def tail_svg(sp):
    return f'<path d="M2 -4 L-15 -11 C-17 -6, -16 2, -13 6 L2 4 Z" fill="{sp.wing}"/>'


def make(key):
    sp = SimpleNamespace(**{**SPECIES[key], "key": key})
    sp.PARTS, sp.VIEW = PARTS, sp.view

    def draw(first, look):
        def g(part, inner):
            return f'<g id="{part}" transform="{first[part]}">{inner}</g>'
        rx, ry = sp.body
        defs = (f'<defs><clipPath id="clip-body"><ellipse cx="0" cy="0" rx="{rx}" ry="{ry}"/></clipPath>'
                f'<clipPath id="clip-head"><circle cx="0" cy="0" r="{sp.head}"/></clipPath></defs>')
        return defs + g("rig", g("wing-far", wing_svg(sp, True)) + g("leg-far", leg_svg(sp, True)) + g("tail", tail_svg(sp)) + g("body", body_svg(sp))
                        + g("leg-near", leg_svg(sp, False)) + g("wing-near", wing_svg(sp, False)) + g("head", head_svg(sp, look, g)))
    sp.draw = draw
    return sp


# --- Poses -----------------------------------------------------------------------------------------

class Geo:
    """Where a bird's parts rest when it stands, from its size."""

    def __init__(self, sp):
        rx, ry = sp.body
        self.rx, self.ry, self.L, self.r = rx, ry, sp.legs, sp.head
        self.by = -(sp.legs + ry * 0.8)
        upright = getattr(sp, "flipper", False)
        self.hx, self.hy = (rx * 0.2, self.by - ry - sp.head * 0.55) if upright else (rx * 0.6, self.by - ry * 0.75 - sp.head * 0.55)
        self.sx, self.sy = (rx * 0.35, self.by - ry * 0.45) if upright else (rx * 0.25, self.by - ry * 0.25)
        self.tx, self.ty = -rx * 0.9, self.by + ry * 0.1


def stand(G, bob=0.0, tilt=0.0, head=(0, 0, 0), wings=(0.0, 0.0), legs=((0, 0), (0, 0)), body_s=(1, 1)):
    """`legs`: (rotation, lift) of the near and far leg; `wings`: rotation of the near and far wing."""
    (rn, ln), (rf, lf) = legs
    return {"rig": (0, 1, 1), "body": (0, G.by + bob, tilt, *body_s), "head": (G.hx + head[0], G.hy + bob + head[1], head[2]),
            "tail": (G.tx, G.ty + bob, tilt * 0.5), "wing-near": (G.sx, G.sy + bob, -wings[0]), "wing-far": (G.sx + 4, G.sy + bob - 3, 8 - wings[1]),
            "leg-near": (G.rx * 0.18, -G.L - ln, rn), "leg-far": (-G.rx * 0.18, -G.L - lf, rf), "eyes": (0, 0), "beak": (0,)}


def nest(G, breath=0.0, head=(0, 0, 0)):
    """Sitting on the ground: legs folded under the body."""
    p = stand(G, head=head, body_s=(1.04 + breath * 0.02, 0.96 - breath * 0.02))
    drop = G.L - 2
    for k in ("body", "head", "tail", "wing-near", "wing-far"):
        v = list(p[k])
        v[1] += drop + (breath * 1.2 if k == "head" else 0)
        p[k] = tuple(v)
    # Legs fold out of sight under the body.
    p["leg-near"] = (G.rx * 0.2, -G.ry * 0.6, 90, 0.01, 0.01)
    p["leg-far"] = (-G.rx * 0.1, -G.ry * 0.6, 90, 0.01, 0.01)
    return p


def step(G, t, period, swing=24.0, lift=4.0, waddle=0.0):
    p = 2 * math.pi * t / period
    s, c = math.sin(p), math.cos(p)
    bob = -abs(c) * 2.5
    return stand(G, bob, waddle * s, (2 * s, 0, -2 * s), (4 * c, 0), ((s * swing, max(0, -c) * lift), (-s * swing, max(0, c) * lift)))


def flap(G, t, period, rig_y=0.0, tuck=True):
    w = wave(t, period)
    p = stand(G, -2 * w, 6, (2, -2, -6), (-55 + 45 * w, -60 + 45 * w), ((70, 4), (64, 4)) if tuck else ((-20, 0), (20, 0)))
    p["rig"] = (rig_y, 1, 1)
    return p


# --- States ----------------------------------------------------------------------------------------

def states(sp):
    G = Geo(sp)
    V = sp.view
    S = lambda name, fn, d, loop=True, w=1, speed=1, **kw: State(name, d, svg(sp, fn, d, loop, **kw), loop, w, speed)  # noqa: E731
    top = G.hy - G.r
    still = stand(G)
    s = {}
    s["idle"] = [
        S("idle", lambda t: stand(G, wave(t, 3.2) * 0.8, 0, (0, wave(t, 3.2) * 0.6, 4 if 0.7 < t / 3.2 < 0.85 else 0), body_s=(1 + wave(t, 3.2) * 0.015, 1 - wave(t, 3.2) * 0.015)), 3.2, w=5),
        S("look", once((0, still), (0.2, stand(G, head=(-2, 0, -12)) | {"eyes": (-2, 0)}), (0.45, stand(G, head=(-2, 0, -12)) | {"eyes": (-2, 0)}),
                       (0.65, stand(G, head=(2, -1, 12)) | {"eyes": (2, -1)}), (0.85, stand(G, head=(2, -1, 12)) | {"eyes": (2, -1)}), (1, still)), 3.0, False, 2),
        S("stretch", once((0, still), (0.3, stand(G, -2, -4, (0, -2, -6), (-80, -86))), (0.55, stand(G, -2, -4, (0, -2, -6), (-70, -78))), (1, still)), 1.8, False,
          look={"eyes": "closed"}),
    ]
    chirp = stand(G, head=(1, -2, -8)) | {"beak": (24,)}
    s["sit"] = [
        S("sit", lambda t: nest(G, wave(t, 4.0), (0, 0, wave(t, 8.0) * 3)), 8.0, w=3),
        S("chirp", once((0, still), (0.25, chirp), (0.45, still), (0.65, chirp), (1, still)), 1.6, False, look={"eyes": "happy"}, fx=(rig.notes(G.hx + 20, top - 4, 1.6),)),
    ]
    waddle = 7 if sp.legs_kind != "thin" else 0
    s["walk"] = [S("walk", lambda t: step(G, t, 0.5, waddle=waddle), 0.5, w=3), S("trot", lambda t: step(G, t, 0.32, 30, 6, waddle * 1.4), 0.32, speed=2.2)]
    sleeping = lambda t: nest(G, wave(t, 4.2), (-G.r * 0.5, 6, -24))  # noqa: E731
    s["sleep"] = [S("sleep", sleeping, 4.2, look={"eyes": "closed"}, fx=(rig.zzz(G.hx + 8, G.hy + G.L - 14),))]
    s["curl"] = [S("curl", lambda t: nest(G, wave(t, 4.6), (-G.r * 0.7, 10, -40)) | {"wing-near": (G.sx, G.sy + G.L - 4, -14)}, 4.6, look={"eyes": "closed"},
                   fx=(rig.zzz(G.hx + 4, G.hy + G.L - 10),))]
    s["pet"] = [S("pet", lambda t: stand(G, 0, 0, (0, 0, wave(t, 0.7) * 8), (-40 - 20 * wave(t, 0.35), -46 - 20 * wave(t, 0.35))) | {"rig": (-abs(wave(t, 0.7)) * 7, 1, 1)},
                  0.7, look={"eyes": "happy"}, fx=(rig.hearts(G.hx, top - 6, sp.back),))]

    def peck(t):
        k = abs(wave(t, 0.8))
        p = stand(G, 0, 18, (6 + 6 * k, 10 + 12 * k, 40 + 20 * k))
        p["beak"] = (10 * k,)
        return p
    s["eat"] = [S("eat", peck, 0.8, look={"eyes": "happy"}, fx=(rig.crumbs(G.hx + G.r + 2, duration=0.8),))]
    s["drag"] = [S("drag", lambda t: flap(G, t, 0.24, tuck=False) | {"leg-near": (G.rx * 0.18, -G.L, 10 * wave(t, 0.48)), "leg-far": (-G.rx * 0.18, -G.L, -10 * wave(t, 0.48))},
                   0.48, look={"eyes": "wide"})]
    s["fall"] = [S("fall", lambda t: flap(G, t, 0.2, tuck=False), 0.4, look={"eyes": "wide"})]
    s["land"] = [S("land", once((0, still | {"rig": (0, 1.16, 0.84), "wing-near": (G.sx, G.sy, 50), "wing-far": (G.sx + 4, G.sy - 3, 60)}),
                                (0.5, still | {"rig": (0, 0.95, 1.06)}), (1, still)), 0.35, False, look={"eyes": "closed"}, fx=(rig.dust(-G.rx, G.rx, 0.35),))]
    s["climb"] = [S("climb", once((0, still | {"rig": (0, 1.1, 0.88)}), (0.45, flap(G, 0.075, 0.3, -14, False)), (0.75, flap(G, 0.15, 0.3, -6, False)), (1, still)), 0.35, False)]
    lean = stand(G, 0, 14, (6, 10, 30)) | {"eyes": (0.5, 1)}
    back = stand(G, 0, -10, (-4, -4, -14), (-40, -50))
    s["peek"] = [
        S("peek", once((0, still), (0.3, lean), (0.75, lean), (1, still)), 1.6, False, 2, look={"eyes": "down"}),
        S("peek-scared", once((0, still), (0.25, lean), (0.45, back), (0.8, back), (1, still)), 1.6, False, look={"eyes": "wide"}, fx=(rig.drop(G.hx + 16, top - 8, 1.6),)),
    ]
    line = rig.waterline(V)
    if sp.swims:
        # Floating: the body rides on the waterline and the feet paddle below it.
        lift = line - G.by - G.ry * 0.15

        def float_(t):
            p = step(G, t, 0.7, 30, 0)
            p["rig"] = (lift + wave(t, 1.4) * 1.5, 1, 1)
            p["body"] = (0, G.by, wave(t, 1.4) * 3)
            return p
        s["swim"] = [S("swim", float_, 1.4, fx=(rig.ripples(V[0] + 30, V[0] + V[2] - 26, line, 1.4),))]
    else:
        s["swim"] = [S("swim", lambda t: flap(G, t, 0.3, -6, False) | {"head": (G.hx, G.hy - 4, -14)}, 0.6, look={"eyes": "wide"},
                       fx=(rig.ripples(V[0] + 30, V[0] + V[2] - 26, line, 0.6),))]
    if sp.flies:
        s["fly"] = [S("fly", lambda t: flap(G, t, 0.3) | {"body": (0, G.by - 2 * wave(t, 0.3), 8)}, 0.3, w=3),
                    S("glide", lambda t: flap(G, 0.075, 0.3) | {"wing-near": (G.sx, G.sy, 40 + 4 * wave(t, 1.2)), "wing-far": (G.sx + 4, G.sy - 3, 50 + 4 * wave(t, 1.2)),
                                                                "rig": (2 * wave(t, 1.2), 1, 1)}, 1.2)]
    return s


def build(dest, key):
    sp = make(key)
    entry = {"id": key, "name": sp.name, "diet": sp.diet, "frame": rig.frame_of(sp.view), "speed": sp.speed}
    if sp.flies:
        entry["flies"] = True
    if sp.swims:
        entry["swims"] = True
    return rig.build(dest, key, entry, states(sp))
