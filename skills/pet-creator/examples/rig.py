#!/usr/bin/env python3
"""A small engine for live-SVG pets: a rig of parts placed by transforms, posed over time.

A pet is drawn once as nested groups (one per moving part) around a ground point under its feet,
facing right. A *pose* maps each part to a few numbers; a pose *function* gives the pose at a time.
`svg()` samples a pose function into CSS keyframes, one @keyframes per part that moves, with the
same transform functions in every keyframe. They play in steps (`steps(1, end)`), like a sprite at
SAMPLES poses per cycle: an image whose animation eases continuously is repainted on every display
frame, and a dozen pets would cost about three times the CPU of sprite sheets. capy shows the
file as an image: the animation runs inside it with no script, and a new state swaps the file.
The first pose is also written as each part's `transform` attribute, so a still frame (or a
system that reduces motion) shows the pet in place.

A species module (four_legs.py, birds.py, critters.py) gives:
  PARTS   part id → kind: "rig" (y, sx, sy), "part" (x, y, rot[, sx, sy]),
          ("pivot", (x, y)) (rot about a point), "offset" (dx, dy), ("scale", (x, y)) (sx, sy)
  draw(first, look) → the SVG markup, `first` giving each part's transform attribute
and builds its states with `svg()` and the effects here.
"""
import math
from pathlib import Path

SAMPLES = 24
# Drawing units → screen pixels; every pet uses the same scale so they keep their relative sizes.
PX = 62 / 184
INK, PINK, LILAC, CREAM = "#4B3630", "#FF7C8B", "#B69EB8", "#FFF2DC"
WATER = "#e8f6ff"

BASE_CSS = """
.blink, .fx { transform-box: fill-box; transform-origin: center; }
@media (prefers-reduced-motion: reduce) { * { animation: none !important; } }
"""


def frame_of(view):
    """Pixel size of the frame that shows `view` (x, y, w, h) at the shared scale."""
    return [round(view[2] * PX), round(view[3] * PX)]


def waterline(view):
    """capy draws a swimming pet 40 % of its height lower and cuts it there: that line in drawing units."""
    return view[1] + view[3] * 0.6


# --- Poses -----------------------------------------------------------------------------------------

def mix(a, b, u):
    """Linear blend of two poses (same parts)."""
    return {k: tuple(x + (y - x) * u for x, y in zip(a[k], b[k])) for k in a}


def once(*keys):
    """A pose function of the fraction played (0–1) from (fraction, pose) keys, eased between them."""
    def at(u):
        for (u0, p0), (u1, p1) in zip(keys, keys[1:]):
            if u <= u1:
                k = (u - u0) / (u1 - u0) if u1 > u0 else 1
                return mix(p0, p1, (1 - math.cos(math.pi * k)) / 2)
        return keys[-1][1]
    at.once = True
    return at


def wave(t, period, cycles=1, phase=0.0):
    return math.sin(2 * math.pi * cycles * t / period + phase)


# --- CSS -------------------------------------------------------------------------------------------

def transform(kind, v, css, scaled=True):
    """A part's transform in CSS (`css`) or SVG attribute syntax; `scaled` False leaves out a scale of 1."""
    v = tuple(0.0 if abs(n) < 0.05 else n for n in v)  # no "-0.0"
    px, deg, sep = ("px", "deg", ", ") if css else ("", "", " ")
    if kind == "rig":
        return f"translate(0{px}{sep}{v[0]:.1f}{px}) scale({v[1]:.3f}{sep}{v[2]:.3f})"
    if kind == "offset":
        return f"translate({v[0]:.1f}{px}{sep}{v[1]:.1f}{px})"
    if isinstance(kind, tuple):
        what, (x, y) = kind
        inner = f"rotate({v[0]:.1f}{deg})" if what == "pivot" else f"scale({v[0]:.3f}{sep}{v[1]:.3f})"
        return f"translate({x}{px}{sep}{y}{px}) {inner} translate({-x}{px}{sep}{-y}{px})"
    x, y, r, *s = v
    sx, sy = s if s else (1, 1)
    scale = f" scale({sx:.3f}{sep}{sy:.3f})" if scaled else ""
    return f"translate({x:.1f}{px}{sep}{y:.1f}{px}) rotate({r:.1f}{deg}){scale}"


def rig_css(parts, fn, duration, loop):
    """Samples `fn` (seconds, or the fraction played for a `once`) into one @keyframes per moving part."""
    played = getattr(fn, "once", False)
    frames = [fn(i / SAMPLES if played else duration * i / SAMPLES) for i in range(SAMPLES + 1)]
    css = []
    # A part that never scales keeps one transform list without it, in every keyframe and the attribute.
    scaled = {part: any(len(f[part]) > 3 and tuple(f[part][3:5]) != (1, 1) for f in frames) for part in parts}
    for part, kind in parts.items():
        values = [transform(kind, f[part], True, scaled[part]) for f in frames]
        if len(set(values)) == 1:
            continue
        steps = " ".join(f"{100 * i / SAMPLES:.4g}% {{ transform: {v}; }}" for i, v in enumerate(values))
        css.append(f"#{part} {{ animation: k-{part} {duration}s steps(1, end) {'infinite' if loop else '1'} both; }}\n@keyframes k-{part} {{ {steps} }}\n")
    return "".join(css), {part: transform(kind, frames[0][part], False, scaled[part]) for part, kind in parts.items()}


def anim(selector, name, duration, keyframes, timing="ease-in-out", iterations="infinite", delay=0.0):
    # Every animation moves in steps, like a sprite: WebKit repaints the image only when a step
    # changes, which keeps a dozen pets cheap. The easing name is kept for readability only.
    timing = "steps(12, end)"
    frames = " ".join(f"{k} {{ {v} }}" for k, v in keyframes.items())
    return f"{selector} {{ animation: {name} {duration}s {timing} {delay}s {iterations} both; }}\n@keyframes {name} {{ {frames} }}\n"


def blink(duration=4.2):
    return anim(".blink", "blink", duration, {"0%, 44.5%, 47.5%, 94%, 97%, 100%": "transform: scaleY(1);", "44.6%, 47.4%, 94.1%, 96.9%": "transform: scaleY(0.12);"}) \
        .replace("steps(12, end)", "steps(1, end)")


class State:
    """One variant of a state: its file name and timing plus the finished SVG text."""

    def __init__(self, name, duration, text, loop=True, weight=1, speed=1):
        self.name, self.duration, self.text, self.loop, self.weight, self.speed = name, duration, text, loop, weight, speed


def svg(species, fn, duration, loop=True, look=None, fx=(), blinking=True):
    """The finished SVG: `species` (PARTS, VIEW, draw), a pose function, and (markup, css) effects."""
    look = look or {}
    css, first = rig_css(species.PARTS, fn, duration, loop)
    if blinking and look.get("eyes", "open") == "open":
        css += blink()
    x, y, w, h = species.VIEW
    fw, fh = frame_of(species.VIEW)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x} {y} {w} {h}" width="{fw}" height="{fh}">\n'
            f"<style>{BASE_CSS}{css}{''.join(c for _, c in fx)}</style>\n"
            f"{species.draw(first, look)}\n{''.join(m for m, _ in fx)}\n</svg>\n")


# --- Effects: each returns (markup, css), placed in drawing units ---------------------------------

def _heart(x, y, s, fill, cls):
    return (f'<g transform="translate({x} {y}) scale({s})"><path class="fx {cls}" d="M0 0 c0 -3.5 5 -5 7 -1.5 c2 -3.5 7 -2 7 1.5 '
            f'c0 4.5 -7 8.5 -7 8.5 c0 0 -7 -4 -7 -8.5 Z" fill="{fill}"/></g>')


def hearts(x, y, second="#FFA95E"):
    """Two hearts and a sparkle rising around (x, y), the top of the head."""
    markup = (_heart(x - 24, y + 6, 1.1, PINK, "heart-1") + _heart(x + 22, y - 4, 0.85, second, "heart-2")
              + f'<path class="fx sparkle" d="M{x + 40} {y + 18} l2 5 l5 2 l-5 2 l-2 5 l-2 -5 l-5 -2 l5 -2 Z" fill="{LILAC}"/>')
    css = (anim(".heart-1", "heart1", 1.7, {"0%": "transform: translate(0px, 8px) scale(0.5); opacity: 0;", "25%": "opacity: 1;", "100%": "transform: translate(-8px, -26px) scale(1.05); opacity: 0;"}, "ease-out")
           + anim(".heart-2", "heart2", 1.7, {"0%": "transform: translate(0px, 6px) scale(0.5); opacity: 0;", "25%": "opacity: 1;", "100%": "transform: translate(10px, -22px) scale(0.95); opacity: 0;"}, "ease-out", delay=0.6)
           + anim(".sparkle", "sparkle", 1.1, {"0%, 100%": "transform: scale(0.5) rotate(0deg); opacity: 0.3;", "50%": "transform: scale(1.15) rotate(25deg); opacity: 1;"}))
    return markup, css


def zzz(x, y):
    """Three «z» drifting up from (x, y)."""
    markup = (f'<g fill="{LILAC}" font-family="sans-serif" font-weight="700"><text class="fx z-1" x="{x}" y="{y}" font-size="13">z</text>'
              f'<text class="fx z-2" x="{x + 10}" y="{y - 16}" font-size="17">Z</text><text class="fx z-3" x="{x + 22}" y="{y - 34}" font-size="12">z</text></g>')
    css = "".join(anim(f".z-{i}", f"z{i}", 3.2, {"0%": "transform: translate(0px, 8px) scale(0.6); opacity: 0;", "30%": "opacity: 1;",
                                                  "100%": "transform: translate(10px, -16px) scale(1.1); opacity: 0;"}, "ease-out", delay=1.07 * (i - 1)) for i in (1, 2, 3))
    return markup, css


def notes(x, y, duration):
    markup = (f'<g class="fx note"><path d="M{x} {y} v-14 l10 -3 v14" fill="none" stroke="{LILAC}" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/>'
              f'<circle cx="{x - 3}" cy="{y + 1}" r="4" fill="{LILAC}"/></g>')
    return markup, anim(".note", "note", duration, {"0%, 20%": "transform: translate(0px, 6px); opacity: 0;", "50%": "opacity: 1;", "100%": "transform: translate(8px, -14px); opacity: 0;"}, iterations="1")


def drop(x, y, duration):
    """A sweat drop by the head: fear."""
    markup = f'<path class="fx drop" d="M{x} {y} c4 6 6 10 2 13 c-4 2 -7 -2 -5 -6 Z" fill="#a6d8ff"/>'
    return markup, anim(".drop", "drop", duration, {"0%, 40%": "transform: translateY(-4px); opacity: 0;", "55%": "opacity: 1;", "100%": "transform: translateY(10px); opacity: 0;"}, "ease-in", "1")


def crumbs(x, y=-4, duration=0.9):
    """Bits of food falling to the ground in front of the mouth at x."""
    markup = "".join(f'<circle class="fx crumb-{i}" cx="{x + 8 * i}" cy="{y}" r="2.4" fill="{c}"/>' for i, c in enumerate(("#7cc35a", "#f39a2c", "#f2626b")))
    css = "".join(anim(f".crumb-{i}", f"crumb{i}", duration, {"0%": "transform: translate(0px, -16px); opacity: 0;", "20%": "opacity: 1;",
                                                               "100%": f"transform: translate({(i - 1) * 6}px, 0px); opacity: 0;"}, "ease-in", delay=duration / 3 * i) for i in range(3))
    return markup, css


def dust(x1, x2, duration):
    markup = "".join(f'<ellipse class="fx dust-{i}" cx="{x}" cy="-2" rx="7" ry="3.5" fill="#d8cfc4"/>' for i, x in enumerate((x1, x2)))
    css = "".join(anim(f".dust-{i}", f"dust{i}", duration, {"0%": "transform: translateX(0px) scale(0.5); opacity: 0.9;",
                                                            "100%": f"transform: translateX({(-1 if i == 0 else 1) * 14}px) scale(1.3); opacity: 0;"}, "ease-out", "1") for i in range(2))
    return markup, css


def ripples(x1, x2, line, duration):
    markup = "".join(f'<path class="fx ripple-{i}" d="M{x - 12} {line:.1f} q12 -5 24 0" fill="none" stroke="{WATER}" stroke-width="3" stroke-linecap="round"/>' for i, x in enumerate((x1, x2)))
    css = "".join(anim(f".ripple-{i}", f"ripple{i}", duration, {"0%": "transform: scale(0.5); opacity: 0.9;", "100%": "transform: scale(1.5); opacity: 0;"}, "ease-out", delay=duration / 2 * i) for i in range(2))
    return markup, css


# --- Output ----------------------------------------------------------------------------------------

def build(dest, folder, entry, states):
    """Writes each variant of `states` (state → [State]) as dest/folder/<name>.svg; returns the pet entry."""
    out = Path(dest) / folder
    out.mkdir(parents=True, exist_ok=True)
    for old in out.glob("*.svg"):
        old.unlink()
    animations = {}
    for state, variants in states.items():
        entries = []
        for v in variants:
            (out / f"{v.name}.svg").write_text(v.text)
            e = {"svg": f"{folder}/{v.name}.svg", "duration": v.duration}
            if not v.loop:
                e["loop"] = False
            if v.weight != 1:
                e["weight"] = v.weight
            if v.speed != 1:
                e["speed"] = v.speed
            entries.append(e)
        animations[state] = entries[0] if len(entries) == 1 else entries
    print(f"wrote {out} ({sum(len(v) for v in states.values())} live SVGs)")
    return {**entry, "scale": 1, "animations": animations}
