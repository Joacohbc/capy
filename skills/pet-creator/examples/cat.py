#!/usr/bin/env python3
"""Generates the built-in cats (black, orange, cow) for plugins/pets.

Same flat style as the capybara (capy's logo: geometric shapes, no outlines) and the same poses:
the pose functions and rows come from capybara.py, and this file only draws a cat from the pose
parameters (head pivot, legs, eyes, mouth, body squash). A cat adds pointed ears, a swaying tail,
whiskers and slit pupils; each coat is a palette plus its markings (stripes, cow patches), clipped
to the body and head so they never spill over the silhouette.

Other four-legged pets can reuse this drawing: a coat may also set `ears`
("cat", "floppy", "fox", "long"), `tail` ("cat", "wag", "bushy", "puff"), `pupil` ("slit", "round"),
`whiskers` (bool), `nose` shape ("cat", "dog") and `legs` (one colour for every leg, like stockings).

Run through capybara.py, which writes plugin.json:  python3 skills/pet-creator/examples/capybara.py
"""
import math

import capybara as cb

W, H = cb.W, cb.H
NECK = (21.5, 12)
BODY = (3, 11, 19.5, 10, 5)                     # x, y, w, h, radius: slimmer than the capybara
BODY_BOTTOM = BODY[1] + BODY[3]
HEAD = (16.6, 4.6, 12.4, 9.2, 4.4)              # x, y, w, h, radius
HIPS = {"rf": 6.4, "rn": 8.9, "ff": 17.3, "fn": 19.8}
HIP_Y = 19.8
LEG = 3.8

COATS = {
    # Charcoal rather than black, so it reads on capy's dark background; yellow eyes.
    "black": {"name": {"es": "Gato negro", "en": "Black cat"}, "fur": "#3b3b46", "shade": "#2e2e38", "dark": "#24242c", "muzzle": "#4d4d5a",
              "ear_in": "#6b4f5e", "nose": "#d98aa0", "iris": "#f2d14b", "ink": "#16161b", "line": "#d6d6de",
              "whisker": "#8f8f99", "belly": None, "marks": "none", "tail_tip": None},
    "orange": {"name": {"es": "Gato naranja", "en": "Orange cat"}, "fur": "#e8954a", "shade": "#cf7a34", "dark": "#b7672a", "muzzle": "#f6d0a8",
               "ear_in": "#f4b39a", "nose": "#e0707f", "iris": "#8fcf5a", "ink": "#2a1810", "line": "#2a1810",
               "whisker": "#fff3e4", "belly": "#f6d0a8", "marks": "stripes", "stripe": "#c4642a", "tail_tip": None},
    "cow": {"name": {"es": "Gato vaca", "en": "Cow cat"}, "fur": "#f1eee8", "shade": "#d8d3ca", "dark": "#2b2b31", "muzzle": "#ffffff",
            "ear_in": "#f3b3bf", "nose": "#ee8fa3", "iris": "#6fa8e3", "ink": "#1c1c22", "line": "#1c1c22",
            "whisker": "#9a9aa3", "belly": None, "marks": "patches", "patch": "#2b2b31", "tail_tip": "#2b2b31"},
}


def g(transform, *children):
    return cb.g(transform, *children)


def leg(coat, name, angle=0.0, length=LEG):
    x, y = HIPS[name], HIP_Y
    color = coat["dark"] if name.endswith("f") else coat["shade"]
    if coat["marks"] == "patches":  # white socks on near legs, dark far legs
        color = coat["shade"] if name.endswith("f") else coat["fur"]
    if coat.get("legs"):
        color = coat["legs"]
    return g(f"rotate({angle:.2f} {x} {y})", f'<rect x="{x - 1.2:.2f}" y="{y - 2:.2f}" width="2.4" height="{length + 2:.2f}" rx="1.2" fill="{color}"/>')


def eye(coat, kind):
    x, y = 24.2, 8.7
    if kind == "closed":
        return f'<path d="M{x - 1:.2f} {y + 0.3:.2f}q1 -1 2 0" fill="none" stroke="{coat["line"]}" stroke-width=".7" stroke-linecap="round"/>'
    if kind == "half":
        return f'<rect x="{x - 1:.2f}" y="{y - 0.1:.2f}" width="2" height=".7" rx=".35" fill="{coat["line"]}"/>'
    rx, ry = (1.15, 1.35) if kind == "wide" else (0.95, 1.15)
    dx, dy = (0.3, 0.45) if kind == "down" else (0, -0.35 if kind == "look" else 0)
    if coat.get("pupil") == "round":
        r = 1.15 if kind == "wide" else 0.95
        return f'<circle cx="{x + dx:.2f}" cy="{y + dy:.2f}" r="{r}" fill="{coat["ink"]}"/>' + cb.glint(x + dx, y + dy, r)
    slit = 0.55 if kind == "wide" else 0.4
    return (f'<ellipse cx="{x + dx:.2f}" cy="{y + dy:.2f}" rx="{rx}" ry="{ry}" fill="{coat["iris"]}"/>'
            f'<rect x="{x + dx - slit / 2:.2f}" y="{y + dy - ry + 0.2:.2f}" width="{slit}" height="{2 * ry - 0.4:.2f}" rx="{slit / 2}" fill="{coat["ink"]}"/>'
            + cb.glint(x + dx, y + dy, rx))


def ears(coat, angle):
    style = coat.get("ears", "cat")
    if style == "floppy":
        # Soft ears hanging beside the head; they swing with `angle` like the cat's twitch.
        back = f'<path d="M18.6 5.4Q16.4 5.8 16.6 10.6Q17.8 11.4 19 9.6Z" fill="{coat["dark"]}"/>'
        front = f'<path d="M20.2 4.8Q23.4 4.8 22.8 10.4Q21.4 11.4 20.2 9.6Q19.6 7 20.2 4.8Z" fill="{coat["dark"]}"/>'
        return g(f"rotate({angle * 0.5:.2f} 20 5)", back, front)
    if style == "fox":
        back = f'<path d="M17.6 7.4L18.2 1.8Q18.5 1 19.2 1.6L22.6 5.4Z" fill="{coat["shade"]}"/>'
        front = (f'<path d="M22.4 5.4L25 1.2Q25.6 .5 26.1 1.3L27.9 6.2Z" fill="{coat["fur"]}"/>'
                 f'<path d="M23.6 5.3L25.3 2.4L26.8 5.8Z" fill="{coat["ear_in"]}"/>'
                 f'<path d="M24.6 2L25 1.2Q25.6 .5 26.1 1.3L26.5 2.3Q25.6 1.6 24.6 2Z" fill="{coat["tip"]}"/>')
        return g(f"rotate({angle:.2f} 22 6)", back, front)
    if style == "long":
        # Tall rabbit ears; the rabbit's frame is taller so they stay in the cell.
        back = f'<ellipse cx="20" cy="0.2" rx="1.5" ry="4.8" transform="rotate(-24 20 4.6)" fill="{coat["shade"]}"/>'
        front = (f'<ellipse cx="22.8" cy="-0.4" rx="1.6" ry="5" transform="rotate(-8 22.8 4.4)" fill="{coat["fur"]}"/>'
                 f'<ellipse cx="22.8" cy="-0.2" rx=".75" ry="3.8" transform="rotate(-8 22.8 4.4)" fill="{coat["ear_in"]}"/>')
        return g(f"rotate({angle * 0.7:.2f} 21.5 5)", back, front)
    # Rounded tips (a quadratic over the apex) read softer than sharp triangles at 2x.
    back_fill = coat["patch"] if coat["marks"] == "patches" else coat["shade"]
    back = f'<path d="M17.8 7.2L18.6 3.2Q18.9 2.3 19.6 2.9L22.4 5.4Z" fill="{back_fill}"/>'
    front = (f'<path d="M22.6 5.2L24.9 2.5Q25.5 1.9 25.9 2.7L27.6 6.2Z" fill="{coat["fur"]}"/>'
             f'<path d="M23.8 5.3L25.2 3.5L26.5 5.8Z" fill="{coat["ear_in"]}"/>')
    return g(f"rotate({angle:.2f} 22 6)", back, front)


def head(coat, p):
    x, y, w, h, r = HEAD
    m = p.get("mouth", 0)
    mouth = f'<ellipse cx="27.1" cy="{12.3 + 0.4 * m:.2f}" rx="{0.5 + 0.4 * m:.2f}" ry="{0.2 + 0.9 * m:.2f}" fill="{cb.MOUTH}"/>' if m > 0.05 else ""
    nose = p.get("nose", 0)
    marks = ""
    if coat["marks"] == "stripes":
        marks = f'<path d="M21.4 4.8v2M23 4.6v2.4M24.6 4.8v2" stroke="{coat["stripe"]}" stroke-width=".8" stroke-linecap="round"/>'
    elif coat["marks"] == "patches":
        marks = f'<ellipse cx="18.8" cy="7.4" rx="3.2" ry="3.6" fill="{coat["patch"]}"/>'
    whiskers = f'<path d="M27.6 11.2l3.4 -.8M27.6 11.9l3.4 .5" stroke="{coat["whisker"]}" stroke-width=".35" stroke-linecap="round"/>' if coat.get("whiskers", True) else ""
    nose_mark = f'<path d="M27.6 {10.1 + nose:.2f}h1.4l-.7 .8z" fill="{coat["nose"]}"/>'
    if coat.get("nose") and coat.get("nose_shape") == "dog":
        nose_mark = f'<ellipse cx="28.6" cy="{10.4 + nose:.2f}" rx="1.1" ry=".8" fill="{coat["nose"]}"/>'
    yuzu = ""
    if p.get("yuzu"):
        yuzu = f'<circle cx="21.4" cy="3.2" r="1.8" fill="{cb.YUZU}"/><ellipse cx="22.4" cy="1.5" rx="1" ry=".5" transform="rotate(-30 22.4 1.5)" fill="{cb.LEAF}"/>'
    return g(f'translate({p.get("hx", 0):.2f} {p.get("hy", 0):.2f}) rotate({p.get("hrot", 0):.2f} {NECK[0]} {NECK[1]})',
             ears(coat, p.get("ear", 0) * 0.6),
             f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{coat["fur"]}"/>',
             f'<g clip-path="url(#head)">{marks}</g>',
             f'<path d="M17.4 11.2l-1.4 1.6l2.2 -.2l-.4 1.2l2 -1z" fill="{coat["fur"]}"/>',
             f'<ellipse cx="26.6" cy="11.3" rx="2.5" ry="1.7" fill="{coat["muzzle"]}"/>',
             nose_mark,
             mouth, whiskers, eye(coat, p.get("eye", "open")), yuzu)


TAIL_W = 2.3


def tail(coat, sway, pose):
    """Upright and swaying (stand), or curled along the body (lie). Kept 1 px inside the cell."""
    color = coat["fur"] if coat["marks"] != "none" else coat["shade"]
    style = coat.get("tail", "cat")
    if style == "puff":
        return f'<circle cx="{3.6 + 0.3 * sway:.2f}" cy="{16 if pose != "lie" else 19:.2f}" r="2.2" fill="{coat["tail_tip"] or coat["fur"]}"/>'
    if style == "wag":
        # A short tail held up that wags fast (its sway runs at 3× the cat's).
        tip_x = 2.6 + 1.6 * math.sin(3 * math.asin(max(-1.0, min(1.0, sway))))
        if pose == "lie":
            return f'<path d="M4.8 18.6Q2.6 19.4 3.4 21.2" fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round"/>'
        return f'<path d="M4.8 14.8Q3 13 {tip_x:.2f} 9.6" fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round"/>'
    if style == "bushy":
        if pose == "lie":
            return (f'<path d="M5 18.4C1.6 18.8 1.6 22 8.4 21.6" fill="none" stroke="{color}" stroke-width="3.4" stroke-linecap="round"/>'
                    f'<circle cx="8.4" cy="21.6" r="1.6" fill="{coat["tail_tip"]}"/>')
        tip_x, tip_y = 2.6 + 0.8 * sway, 12.6
        return (f'<path d="M5.4 15.6C2.6 15.8 {2 + 0.6 * sway:.2f} 14 {tip_x:.2f} {tip_y}" fill="none" stroke="{color}" stroke-width="3.6" stroke-linecap="round"/>'
                f'<circle cx="{tip_x:.2f}" cy="{tip_y}" r="1.7" fill="{coat["tail_tip"]}"/>')
    if pose == "lie":
        return f'<path d="M4.6 18.6C1.8 19 2 21.4 7.5 21.2" fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round"/>'
    tip_x, tip_y = 3.1 + 1.2 * sway, 5.8
    out = f'<path d="M4.8 15.5C2.2 14.6 {1.9 + 0.8 * sway:.2f} 9.4 {tip_x:.2f} {tip_y}" fill="none" stroke="{color}" stroke-width="{TAIL_W}" stroke-linecap="round"/>'
    if coat["tail_tip"]:
        out += f'<circle cx="{tip_x:.2f}" cy="{tip_y + 0.2}" r="1.25" fill="{coat["tail_tip"]}"/>'
    if coat["marks"] == "stripes":
        out += f'<path d="M2.6 11.6h2.2M{2.3 + sway * 0.6:.2f} 8.6h2" stroke="{coat["stripe"]}" stroke-width=".9" stroke-linecap="round"/>'
    return out


SIT_HAUNCH = (10, 18.2, 6.4, 5.2)      # ellipse cx, cy, rx, ry
SIT_CHEST = (9.4, 8.6, 11.6, 12.4, 5.4, -14)  # rect x, y, w, h, radius, tilt (deg, about 15 20)


def sit_cat(coat, p):
    """Sitting upright: haunch on the ground, chest up, straight front legs, tail curled round the feet."""
    sy = p.get("bsy", 1)
    cx, cy, rx, ry = SIT_HAUNCH
    x, y, w, h, r, tilt = SIT_CHEST
    breathe = f"translate(0 23.4) scale(1 {sy:.3f}) translate(0 -23.4)"
    marks = ""
    if coat["belly"]:
        marks += f'<ellipse cx="19.4" cy="16.8" rx="2.4" ry="4.2" fill="{coat["belly"]}"/>'
    if coat["marks"] == "stripes":
        marks += (f'<path d="M7 14.6q2 1.6 2.4 4.4M10.4 13.4q1.8 1.8 2 4.6M12.6 9.6v3" fill="none" stroke="{coat["stripe"]}" stroke-width="1.2" stroke-linecap="round"/>')
    elif coat["marks"] == "patches":
        marks += (f'<ellipse cx="8" cy="16.6" rx="4" ry="3.2" fill="{coat["patch"]}"/>'
                  f'<ellipse cx="14.6" cy="10.6" rx="2.6" ry="2" fill="{coat["patch"]}"/>')
    far_leg = coat["shade"] if coat["marks"] == "patches" else coat["dark"]
    near_leg = coat["fur"] if coat["marks"] == "patches" else coat["shade"]
    sway = p.get("tail", 0)
    tail_color = coat["dark"] if coat["marks"] == "none" else coat["shade"]  # darker than the haunch it crosses
    style = coat.get("tail", "cat")
    width = 3.2 if style == "bushy" else 2
    curl = (f'<path d="M5 21C2.6 22.4 4.4 23 9.4 22.8C11.6 22.7 {13.2 + sway:.2f} {22.4 - 0.8 * max(0.0, sway):.2f} {14.2 + 0.8 * sway:.2f} {21.6 - 1.4 * max(0.0, sway):.2f}" '
            f'fill="none" stroke="{tail_color}" stroke-width="{width}" stroke-linecap="round"/>')
    if style in ("puff", "wag"):
        curl = f'<circle cx="4.6" cy="21.8" r="{2 if style == "puff" else 1.3}" fill="{coat["tail_tip"] or tail_color}"/>'
    elif coat["tail_tip"]:
        curl += f'<circle cx="{14.2 + 0.8 * sway:.2f}" cy="{21.6 - 1.4 * max(0.0, sway):.2f}" r="1.1" fill="{coat["tail_tip"]}"/>'
    body = g(breathe,
             f'<rect x="17.2" y="15" width="2.4" height="8.8" rx="1.2" fill="{far_leg}"/>',
             f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" fill="{coat["fur"]}"/>',
             f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" transform="rotate({tilt} 15 20)" fill="{coat["fur"]}"/>',
             f'<g clip-path="url(#sit)">{marks}</g>',
             f'<rect x="19.6" y="15" width="2.4" height="8.8" rx="1.2" fill="{near_leg}"/>',
             f'<ellipse cx="12.4" cy="23" rx="2.6" ry="1" fill="{near_leg}"/>')
    head_p = {**p, "hy": p.get("hy", 0) - 1.0, "hrot": p.get("hrot", 0) - 6}
    return body + head(coat, head_p) + curl + "".join(p.get("extras", []))


def draw_for(coat):
    def draw(p):
        pose = p.get("pose", "stand")
        if pose == "sit":
            return sit_cat(coat, p)
        # Pointed ears stand taller than the capybara's: a lifted cat would leave the cell.
        bx, by = p.get("bx", 0), max(p.get("by", 0), coat.get("max_lift", -1.2))
        legs = p.get("legs", {})
        length = p.get("leg", cb.LEG) + (LEG - cb.LEG)
        sy = p.get("bsy", 1)
        b = BODY_BOTTOM
        brot = p.get("brot", 0)
        body_t = f'translate({bx:.2f} {by:.2f}) rotate({brot:.2f} {p.get("bpx", 12.5)} {p.get("bpy", b)}) translate(0 {b}) scale(1 {sy:.3f}) translate(0 {-b})'
        far = near = extra = ""
        if pose == "stand":
            far = g(f"translate({bx:.2f} {by:.2f})", leg(coat, "rf", legs.get("rf", 0), length), leg(coat, "ff", legs.get("ff", 0), length))
            near = g(f"translate({bx:.2f} {by:.2f})", leg(coat, "rn", legs.get("rn", 0), length), leg(coat, "fn", legs.get("fn", 0), length))
        elif pose == "lie":
            extra = f'<rect x="17.6" y="22.4" width="3.4" height="1.5" rx=".75" fill="{coat["fur"]}"/>'
        x, y, w, h, r = BODY
        marks = ""
        if coat["belly"]:
            marks += f'<ellipse cx="13.5" cy="20.6" rx="6.5" ry="2.4" fill="{coat["belly"]}"/>'
        if coat["marks"] == "stripes":
            marks += f'<path d="M8 11v3.4M11.4 11v4M14.8 11v3.4" stroke="{coat["stripe"]}" stroke-width="1.3" stroke-linecap="round"/>'
        elif coat["marks"] == "patches":
            marks += (f'<ellipse cx="7.5" cy="13.4" rx="4" ry="2.8" fill="{coat["patch"]}"/>'
                      f'<ellipse cx="16.6" cy="17.6" rx="3.2" ry="2.3" fill="{coat["patch"]}"/>')
        body = f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{coat["fur"]}"/><g clip-path="url(#body)">{marks}</g>'
        unsquash = f"translate(0 {b}) scale(1 {1 / sy:.3f}) translate(0 {-b})"
        return (g(body_t, tail(coat, p.get("tail", 0), pose)) + far
                + g(body_t, body, g(unsquash, head(coat, p))) + near + extra + "".join(p.get("extras", [])))

    x, y, w, h, r = BODY
    hx_, hy_, hw, hh, hr = HEAD
    draw.defs = (f'<clipPath id="body"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}"/></clipPath>'
                 f'<clipPath id="head"><rect x="{hx_}" y="{hy_}" width="{hw}" height="{hh}" rx="{hr}"/></clipPath>'
                 f'<clipPath id="sit"><ellipse cx="{SIT_HAUNCH[0]}" cy="{SIT_HAUNCH[1]}" rx="{SIT_HAUNCH[2]}" ry="{SIT_HAUNCH[3]}"/>'
                 f'<rect x="{SIT_CHEST[0]}" y="{SIT_CHEST[1]}" width="{SIT_CHEST[2]}" height="{SIT_CHEST[3]}" rx="{SIT_CHEST[4]}" transform="rotate({SIT_CHEST[5]} 15 20)"/></clipPath>')
    return draw


def with_tail(pose):
    """Adds a slow tail sway to a capybara pose (cats always move their tail)."""
    def wrapped(i, n):
        p = dict(pose(i, n))
        p.setdefault("tail", math.sin(2 * math.pi * i / n))
        return p
    return wrapped


def build(dest):
    """Writes cat-<coat>.svg for every coat and returns their `contributes.pets` entries."""
    rows = [(name, frames, fps, weight, loop, speed, with_tail(pose)) for name, frames, fps, weight, loop, speed, pose in cb.ROWS]
    entries = []
    for key, coat in COATS.items():
        file = f"cat-{key}.svg"
        entries.append({"id": f"cat-{key}", "name": coat["name"], "diet": ["fish", "meat", "milk"], "sprite": file, "frame": [W, H], "scale": 2, "speed": 26,
                        "animations": cb.write_sheet(dest, file, rows, draw_for(coat))})
    return entries
