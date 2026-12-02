#!/usr/bin/env python3
"""The frog and the snail as live SVGs, in the same flat kawaii style as four_legs.py.

The frog sits on big folded thighs with its eyes on bumps on top of a wide head; it hops instead
of walking, swims with frog kicks, croaks with a throat sac and catches food with its tongue.
The snail slides on a long foot that stretches and gathers, carries a spiral shell, and hides in
it to sleep or when it falls.
"""
import math
from types import SimpleNamespace

import rig
from rig import INK, PINK, State, once, svg, wave

FROG = dict(name={"es": "Rana", "en": "Frog"}, diet=["bug"], speed=20, swims=True, view=(-52, -100, 120, 106),
            skin="#8BCB6A", far="#6EAD55", belly="#EAF5C8", spots="#76B85A")
SNAIL = dict(name={"es": "Caracol", "en": "Snail"}, diet=["plant"], speed=8, swims=False, view=(-56, -92, 124, 98),
             skin="#EFDCC4", far="#D8C2A6", shell="#FF9E7A", spiral="#E0775A", shine="#FFC2A6")


def eye_dots(spots, kind, r=3.8, line=INK):
    out = []
    for x, y in spots:
        if kind == "open":
            out.append(f'<circle class="blink" cx="{x}" cy="{y}" r="{r}" fill="{INK}"/>')
        elif kind == "down":
            out.append(f'<circle cx="{x + 0.5}" cy="{y + 2}" r="{r}" fill="{INK}"/>')
        elif kind == "wide":
            out.append(f'<circle cx="{x}" cy="{y}" r="{r * 1.3:.1f}" fill="{INK}"/><circle cx="{x + 1.5}" cy="{y - 1.8}" r="1.6" fill="#fff"/>')
        elif kind == "happy":
            out.append(f'<path d="M{x - 4} {y + 1.5} C{x - 2.5} {y - 3}, {x + 2.5} {y - 3}, {x + 4} {y + 1.5}" fill="none" stroke="{line}" stroke-width="2.4" stroke-linecap="round"/>')
        else:
            out.append(f'<path d="M{x - 4} {y} C{x - 2} {y + 3.5}, {x + 2} {y + 3.5}, {x + 4} {y}" fill="none" stroke="{line}" stroke-width="2.3" stroke-linecap="round"/>')
    return "".join(out)


# --- Frog ------------------------------------------------------------------------------------------

FROG_PARTS = {"rig": "rig", "leg-bf": "part", "leg-ff": "part", "body": "part", "leg-bn": "part", "leg-fn": "part",
              "head": "part", "eyes": "offset", "mouth": ("scale", (3, 8)), "tongue": ("scale", (16, 8)), "throat": ("scale", (6, 14))}


def frog_draw(sp, first, look):
    def g(part, inner):
        return f'<g id="{part}" transform="{first[part]}">{inner}</g>'

    def back_leg(fill):
        return f'<ellipse cx="-2" cy="4" rx="15" ry="11" fill="{fill}"/><ellipse cx="9" cy="15" rx="14" ry="4.6" fill="{fill}"/>'

    def front_leg(fill):
        # The shoulder sits well inside the body, so the arm stays attached when it swings out.
        return f'<rect x="-3.5" y="-10" width="7" height="32" rx="3.5" fill="{fill}"/><ellipse cx="3" cy="21" rx="6.5" ry="3.2" fill="{fill}"/>'
    eyes = look.get("eyes", "open")
    mouth_open = look.get("mouth") == "open"
    mouth = (f'<path d="M-8 6 C-2 18, 12 18, 16 6 Z" fill="#8a3b44"/><path d="M-2 12 C2 15, 8 15, 12 12 C8 10, 2 10, -2 12 Z" fill="{PINK}"/>' if mouth_open else
             f'<path d="M-10 6 C-4 12, 8 12, 14 5" fill="none" stroke="{INK}" stroke-width="2.4" stroke-linecap="round"/>')
    head = (f'<circle cx="-9" cy="-13" r="10" fill="{sp.far}"/><circle cx="12" cy="-13" r="10" fill="{sp.skin}"/>'
            f'<ellipse cx="2" cy="0" rx="26" ry="17" fill="{sp.skin}"/><circle cx="-9" cy="-12" r="9" fill="{sp.skin}"/>'
            f'<ellipse cx="2" cy="9" rx="20" ry="8" fill="{sp.belly}" opacity=".55"/>'
            f'<ellipse cx="-15" cy="3" rx="5" ry="3.2" fill="{PINK}"/><ellipse cx="20" cy="3" rx="4.4" ry="3" fill="{PINK}"/>'
            f'<circle cx="-1" cy="-1" r="1.1" fill="{INK}"/><circle cx="4" cy="-1" r="1.1" fill="{INK}"/>'
            + g("tongue", f'<path d="M16 7 L44 7" stroke="{PINK}" stroke-width="4" stroke-linecap="round"/><circle cx="45" cy="7" r="4" fill="{PINK}"/>')
            + g("mouth", mouth) + g("eyes", eye_dots(((-9, -14), (12, -14)), eyes, 4)))
    body = (f'<ellipse cx="0" cy="0" rx="24" ry="19" fill="{sp.skin}"/><g clip-path="url(#clip-body)"><ellipse cx="10" cy="10" rx="18" ry="14" fill="{sp.belly}"/></g>'
            f'<circle cx="-10" cy="-8" r="3.5" fill="{sp.spots}"/><circle cx="-2" cy="-13" r="2.5" fill="{sp.spots}"/>')
    throat = f'<ellipse cx="6" cy="14" rx="9" ry="7" fill="{sp.belly}"/>'
    return (f'<defs><clipPath id="clip-body"><ellipse cx="0" cy="0" rx="24" ry="19"/></clipPath></defs>'
            + g("rig", g("leg-bf", back_leg(sp.far)) + g("leg-ff", front_leg(sp.far)) + g("leg-fn", front_leg(sp.skin))
                + g("body", body) + g("leg-bn", back_leg(sp.skin)) + g("head", g("throat", throat) + head)))


def frog_pose(bob=0.0, tilt=-16.0, head=(0, 0, 0), back=0.0, front=0.0, air=0.0, throat=1.0, tongue=0.01, mouth=1.0):
    return {"rig": (-air, 1, 1), "body": (-6, -24 + bob, tilt), "head": (12 + head[0], -42 + bob + head[1], head[2]),
            "leg-bn": (-14, -20, back), "leg-bf": (-6, -21, back * 0.9), "leg-fn": (11, -22, front), "leg-ff": (17, -22, front * 0.9),
            "eyes": (0, 0), "mouth": (1, mouth), "tongue": (tongue, 1), "throat": (throat, throat)}


def frog_hop(t, period, height=18.0):
    u = (t / period) % 1
    air = math.sin(math.pi * u)
    return frog_pose(-2 * air, -16 + 10 * air, (2 * air, -2 * air, -4 * air), 40 * air, -30 * air, air * height)


def frog_states(sp):
    S = lambda name, fn, d, loop=True, w=1, speed=1, **kw: State(name, d, svg(sp, fn, d, loop, **kw), loop, w, speed)  # noqa: E731
    still = frog_pose()
    croak = frog_pose(head=(0, -2, -6), throat=1.6)
    s = {"idle": [S("idle", lambda t: frog_pose(wave(t, 3.0) * 0.8, throat=1 + 0.12 * max(0, wave(t, 1.5))), 3.0, w=5),
                  S("look", once((0, still), (0.25, frog_pose(head=(-2, 0, -10)) | {"eyes": (-2, 0)}), (0.5, frog_pose(head=(-2, 0, -10)) | {"eyes": (-2, 0)}),
                                 (0.7, frog_pose(head=(2, -1, 8)) | {"eyes": (2, 0)}), (1, still)), 2.6, False, 2)],
         "sit": [S("sit", lambda t: frog_pose(wave(t, 4.0) * 0.6), 4.0, w=3),
                 S("croak", once((0, still), (0.25, croak), (0.45, still), (0.65, croak), (1, still)), 1.6, False, look={"eyes": "happy"}, fx=(rig.notes(28, -78, 1.6),))],
         "walk": [S("walk", lambda t: frog_hop(t, 0.6), 0.6, w=3), S("trot", lambda t: frog_hop(t, 0.42, 26), 0.42, speed=2.2)],
         "sleep": [S("sleep", lambda t: frog_pose(2 + wave(t, 4.2), -10, (-2, 6, 8), throat=1 + 0.08 * wave(t, 4.2)), 4.2, look={"eyes": "closed"}, fx=(rig.zzz(30, -60),))],
         "pet": [S("pet", lambda t: frog_pose(0, -16, (0, 0, wave(t, 0.7) * 6), 10, -40 - 20 * abs(wave(t, 0.35)), abs(wave(t, 0.7)) * 10), 0.7,
                   look={"eyes": "happy"}, fx=(rig.hearts(12, -72, sp.skin),))]}
    tongue = once((0, still), (0.2, frog_pose(head=(2, 4, 10), mouth=1.6)), (0.4, frog_pose(head=(2, 4, 10), tongue=1, mouth=1.6)), (0.6, frog_pose(head=(2, 4, 10), mouth=1.6)), (1, still))
    s["eat"] = [State("eat", 0.9, svg(sp, lambda t: tongue((t / 0.9) % 1), 0.9, True, look={"eyes": "happy"}, fx=(rig.crumbs(44, duration=0.9),)))]
    s["drag"] = [S("drag", lambda t: frog_pose(-6, -40 + 6 * wave(t, 0.9), (0, -4, -8), -60 + 10 * wave(t, 0.45), 20 - 10 * wave(t, 0.45)), 0.9, look={"eyes": "wide"})]
    s["fall"] = [S("fall", lambda t: frog_pose(-4, -6, (0, -2, 0), 50 + 8 * wave(t, 0.4), -50 - 8 * wave(t, 0.4)), 0.4, look={"eyes": "wide"})]
    s["land"] = [S("land", once((0, still | {"rig": (0, 1.18, 0.82)}), (0.5, still | {"rig": (0, 0.95, 1.06)}), (1, still)), 0.35, False, look={"eyes": "closed"},
                   fx=(rig.dust(-30, 30, 0.35),))]
    s["climb"] = [S("climb", once((0, still | {"rig": (0, 1.1, 0.88)}), (0.45, frog_hop(0.25, 0.5, 22)), (1, still)), 0.35, False)]
    lean = frog_pose(head=(6, 8, 20), tilt=-4) | {"eyes": (0.5, 1)}
    back = frog_pose(head=(-4, -4, -12), tilt=-24)
    s["peek"] = [S("peek", once((0, still), (0.3, lean), (0.75, lean), (1, still)), 1.6, False, 2, look={"eyes": "down"}),
                 S("peek-scared", once((0, still), (0.25, lean), (0.45, back), (0.8, back), (1, still)), 1.6, False, look={"eyes": "wide"}, fx=(rig.drop(30, -82, 1.6),))]
    line = rig.waterline(sp.view)

    def kick(t):
        k = wave(t, 0.8)
        return frog_pose(0, 10, (6, 12, 14), 30 + 40 * k, -40 + 20 * k) | {"rig": (line + 40 + wave(t, 1.6) * 1.5, 1, 1)}
    s["swim"] = [S("swim", kick, 1.6, fx=(rig.ripples(-24, 50, line, 1.6),))]
    s["curl"] = s["sleep"]
    return s


# --- Snail -----------------------------------------------------------------------------------------

SNAIL_PARTS = {"rig": "rig", "body": "part", "shell": "part", "head": "part", "stalk-l": ("pivot", (-4, -10)), "stalk-r": ("pivot", (6, -10)),
               "eyes": "offset", "mouth": ("scale", (4, 6))}


def snail_draw(sp, first, look):
    def g(part, inner):
        return f'<g id="{part}" transform="{first[part]}">{inner}</g>'
    eyes = look.get("eyes", "open")
    foot = (f'<path d="M-44 0 C-50 0, -50 -9, -40 -10 L22 -10 C30 -10, 38 -6, 40 0 Z" fill="{sp.skin}"/>'
            f'<path d="M-44 0 L40 0" stroke="{sp.far}" stroke-width="3" stroke-linecap="round"/>')
    shell = (f'<circle cx="0" cy="0" r="27" fill="{sp.shell}"/>'
             f'<path d="M3 3 C3 -5, -9 -5, -9 4 C-9 15, 9 16, 12 4 C15 -10, -3 -19, -16 -10 C-26 -2, -22 18, -8 22" fill="none" stroke="{sp.spiral}" stroke-width="4.5" stroke-linecap="round"/>'
             f'<ellipse cx="-10" cy="-15" rx="7" ry="4" transform="rotate(-30 -10 -15)" fill="{sp.shine}" opacity=".8"/>')
    stalk = lambda x: f'<path d="M{x} -10 L{x + 2} -28" stroke="{sp.skin}" stroke-width="5" stroke-linecap="round"/><circle cx="{x + 2}" cy="-29" r="4.2" fill="{sp.skin}"/>'  # noqa: E731
    mouth = (f'<path d="M0 6 C1 11, 7 11, 8 6 Z" fill="#8a3b44"/>' if look.get("mouth") == "open" else
             f'<path d="M0 6 C1.5 9, 6.5 9, 8 6" fill="none" stroke="{INK}" stroke-width="2.2" stroke-linecap="round"/>')
    head = (g("stalk-l", stalk(-4)) + g("stalk-r", stalk(6)) + f'<ellipse cx="2" cy="0" rx="14" ry="13" fill="{sp.skin}"/>'
            f'<ellipse cx="-7" cy="5" rx="4" ry="2.6" fill="{PINK}"/><ellipse cx="12" cy="5" rx="3.4" ry="2.4" fill="{PINK}"/>'
            + g("eyes", eye_dots(((-3, -1), (8, -1)), eyes, 3.2)) + g("mouth", mouth))
    neck = f'<path d="M20 -8 C22 -20, 26 -28, 34 -30 C42 -30, 44 -18, 40 0 L22 0 Z" fill="{sp.skin}"/>'
    return g("rig", g("body", foot + neck) + g("head", head) + g("shell", shell))


def snail_pose(stretch=1.0, bob=0.0, head=(0, 0, 0), stalks=(0, 0), hide=0.0, shell_r=0.0):
    """`hide` 0–1 pulls the body and head into the shell."""
    out = 1 - hide
    return {"rig": (0, 1, 1), "body": (8 * hide, 0, 0, stretch * (0.25 + 0.75 * out), 0.4 + 0.6 * out),
            "head": (34 * stretch - 28 * hide + head[0], -36 + bob + head[1] + 22 * hide, head[2], 0.2 + 0.8 * out, 0.2 + 0.8 * out),
            "shell": (-10 + 6 * hide, -36 + bob + 8 * hide, shell_r), "stalk-l": (stalks[0],), "stalk-r": (stalks[1],), "eyes": (0, 0), "mouth": (1, 1)}


def snail_states(sp):
    S = lambda name, fn, d, loop=True, w=1, speed=1, **kw: State(name, d, svg(sp, fn, d, loop, **kw), loop, w, speed)  # noqa: E731
    still = snail_pose()
    hidden = snail_pose(hide=1)
    wiggle = lambda t, p: (8 * wave(t, p), -8 * wave(t, p, 1, 1))  # noqa: E731
    s = {"idle": [S("idle", lambda t: snail_pose(1 + 0.02 * wave(t, 3.2), wave(t, 3.2) * 0.8, stalks=wiggle(t, 3.2)), 3.2, w=5),
                  S("look", once((0, still), (0.3, snail_pose(head=(-2, 0, -12), stalks=(-20, -10)) | {"eyes": (-2, 0)}),
                                 (0.65, snail_pose(head=(2, -2, 10), stalks=(16, 20)) | {"eyes": (2, 0)}), (1, still)), 3.0, False, 2)],
         "sit": [S("sit", lambda t: snail_pose(0.94, wave(t, 5.0) * 0.5, stalks=wiggle(t, 5.0)), 5.0, w=3)]}

    def slide(t, period):
        k = wave(t, period)
        return snail_pose(1 + 0.08 * k, 1.2 * k, (0, 0, -3 * k), wiggle(t, period), shell_r=2 * k)
    s["walk"] = [S("walk", lambda t: slide(t, 1.4), 1.4, w=3), S("trot", lambda t: slide(t, 0.9), 0.9, speed=1.8)]
    s["sleep"] = [S("sleep", lambda t: hidden | {"shell": (-4, -28 + 0.6 * wave(t, 4.2), 0)}, 4.2, look={"eyes": "closed"}, fx=(rig.zzz(18, -52),))]
    s["curl"] = s["sleep"]
    s["pet"] = [S("pet", lambda t: snail_pose(1, -abs(wave(t, 0.7)) * 3, (0, 0, wave(t, 0.7) * 8), (20 * wave(t, 0.35), -20 * wave(t, 0.35))), 0.7,
                  look={"eyes": "happy"}, fx=(rig.hearts(20, -78, sp.shell),))]
    s["eat"] = [S("eat", lambda t: snail_pose(1.04, 0, (4, 10 + 3 * abs(wave(t, 0.9)), 18), (10, 14)) | {"mouth": (1, 0.6 + 0.6 * abs(wave(t, 0.9)))}, 0.9,
                  look={"eyes": "happy", "mouth": "open"}, fx=(rig.crumbs(44, duration=0.9),))]
    s["drag"] = [S("drag", lambda t: snail_pose(0.9, 0, (0, 4, 10 + 6 * wave(t, 0.9)), (30, 30)) | {"body": (0, 0, 8 * wave(t, 0.9), 0.9, 1)}, 0.9, look={"eyes": "wide"})]
    s["fall"] = [S("fall", lambda t: hidden | {"shell": (-4, -28, 40 * t / 0.4 * 9)}, 0.4)]
    s["land"] = [S("land", once((0, hidden), (0.5, hidden), (1, still)), 0.6, False, look={"eyes": "closed"}, fx=(rig.dust(-36, 36, 0.6),))]
    s["climb"] = [S("climb", once((0, still), (0.5, snail_pose(1.12, -6, (2, -6, -10))), (1, still)), 0.35, False)]
    s["peek"] = [S("peek", once((0, still), (0.3, snail_pose(1.06, 0, (8, 12, 26), (24, 28))), (0.75, snail_pose(1.06, 0, (8, 12, 26), (24, 28))), (1, still)), 1.6, False, 2,
                   look={"eyes": "down"}),
                 S("peek-scared", once((0, still), (0.25, snail_pose(1.06, 0, (8, 12, 26))), (0.45, hidden), (0.8, hidden), (1, still)), 1.8, False, look={"eyes": "wide"},
                   fx=(rig.drop(40, -76, 1.8),))]
    return s


def make(key):
    data, parts, draw = (FROG, FROG_PARTS, frog_draw) if key == "frog" else (SNAIL, SNAIL_PARTS, snail_draw)
    sp = SimpleNamespace(**{**data, "key": key})
    sp.PARTS, sp.VIEW = parts, sp.view
    sp.draw = lambda first, look: draw(sp, first, look)
    return sp


def states(sp):
    return frog_states(sp) if sp.key == "frog" else snail_states(sp)


def build(dest, key):
    sp = make(key)
    entry = {"id": key, "name": sp.name, "diet": sp.diet, "frame": rig.frame_of(sp.view), "speed": sp.speed}
    if sp.swims:
        entry["swims"] = True
    return rig.build(dest, key, entry, states(sp))
