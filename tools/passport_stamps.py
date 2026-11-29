#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Draws the Passport stamp artwork into assets/passport/stamps.

Rune rasterises SVG without fonts, so stamp lettering is drawn here as monoline strokes on circular
paths. Every stamp is one colour (black) on transparent: the interface tints it with the card's ink.

    python3 tools/passport_stamps.py
"""

import math
from pathlib import Path

SIZE = 256
C = SIZE / 2
OUT = Path(__file__).resolve().parent.parent / "assets" / "passport" / "stamps"

RING = 9.0
HAIRLINE = 4.2
LETTER = 4.4
CAP = 6.0  # glyph grid height; letters are drawn on a 6-unit cap height


def ellipse(cx, cy, rx, ry, start=0.0, end=360.0, steps=28):
    return [
        (cx + rx * math.cos(math.radians(a)), cy + ry * math.sin(math.radians(a)))
        for a in (start + (end - start) * i / steps for i in range(steps + 1))
    ]


# Monoline capitals on a cap-height-6 grid: (advance width, [polylines]).
GLYPHS = {
    "A": (4.0, [[(0, 6), (2, 0), (4, 6)], [(0.7, 4), (3.3, 4)]]),
    "B": (3.6, [[(0, 3), (2.5, 3), (3.3, 2.3), (3.3, 0.7), (2.5, 0), (0, 0), (0, 6), (2.7, 6), (3.6, 5.2), (3.6, 3.8), (2.7, 3)]]),
    "C": (3.8, [ellipse(2.1, 3, 2.1, 3, 40, 320)]),
    "D": (3.8, [[(0, 0), (0, 6), (1.6, 6), (3.3, 5.0), (3.8, 3), (3.3, 1.0), (1.6, 0), (0, 0)]]),
    "E": (3.2, [[(3.2, 0), (0, 0), (0, 6), (3.2, 6)], [(0, 3), (2.6, 3)]]),
    "F": (3.2, [[(3.2, 0), (0, 0), (0, 6)], [(0, 3), (2.6, 3)]]),
    "G": (4.0, [ellipse(2.1, 3, 2.1, 3, 40, 345), [(2.3, 3.4), (4.1, 3.4), (4.1, 5.4)]]),
    "H": (3.8, [[(0, 0), (0, 6)], [(3.8, 0), (3.8, 6)], [(0, 3), (3.8, 3)]]),
    "I": (0.0, [[(0, 0), (0, 6)]]),
    "L": (3.0, [[(0, 0), (0, 6), (3.0, 6)]]),
    "M": (4.6, [[(0, 6), (0, 0), (2.3, 4.2), (4.6, 0), (4.6, 6)]]),
    "N": (3.8, [[(0, 6), (0, 0), (3.8, 6), (3.8, 0)]]),
    "O": (4.4, [ellipse(2.2, 3, 2.2, 3)]),
    "P": (3.5, [[(0, 6), (0, 0), (2.5, 0), (3.5, 0.9), (3.5, 2.3), (2.5, 3.2), (0, 3.2)]]),
    "R": (3.6, [[(0, 6), (0, 0), (2.5, 0), (3.5, 0.9), (3.5, 2.3), (2.5, 3.2), (0, 3.2)], [(2.0, 3.2), (3.6, 6)]]),
    "S": (3.6, [[(3.4, 0.9), (2.6, 0), (1.0, 0), (0.2, 0.8), (0.2, 2.0), (1.0, 2.8), (2.6, 3.1), (3.5, 3.9), (3.5, 5.1), (2.6, 6), (1.0, 6), (0.1, 5.1)]]),
    "T": (3.8, [[(0, 0), (3.8, 0)], [(1.9, 0), (1.9, 6)]]),
    "U": (3.8, [[(0, 0), (0, 4.4), (0.8, 5.7), (1.9, 6), (3.0, 5.7), (3.8, 4.4), (3.8, 0)]]),
    "V": (4.0, [[(0, 0), (2, 6), (4, 0)]]),
    "Y": (4.0, [[(0, 0), (2, 3), (4, 0)], [(2, 3), (2, 6)]]),
    "1": (1.8, [[(0, 1.2), (1.8, 0), (1.8, 6)]]),
    "0": (3.6, [ellipse(1.8, 3, 1.8, 3)]),
    " ": (2.2, []),
    "·": (0.0, [[(0, 3), (0, 3.01)]]),
}
TRACKING = 1.7  # grid units between letters


def advance(ch):
    return GLYPHS[ch][0]


def text_width(text):
    return sum(advance(ch) for ch in text) + TRACKING * (len(text) - 1)


def transform(points, scale, rotate_deg, radius, glyph_dx, bottom):
    """Places glyph points on the circle. Top text stands outward, bottom text inward."""
    out = []
    for x, y in points:
        gx = (x - glyph_dx) * scale
        if bottom:
            gy = radius + (y - CAP) * scale + CAP * scale  # cap top at radius
        else:
            gy = -radius + (y - CAP) * scale  # baseline at radius
        a = math.radians(rotate_deg)
        rx = gx * math.cos(a) - gy * math.sin(a)
        ry = gx * math.sin(a) + gy * math.cos(a)
        out.append((C + rx, C + ry))
    return out


def arc_text(text, radius, cap_px, bottom=False, centre=None):
    """Polylines for `text` centred on the top (or bottom) of a circle of `radius`."""
    scale = cap_px / CAP
    lines = []
    total = text_width(text) * scale
    centre = (90.0 if bottom else -90.0) if centre is None else centre
    span = math.degrees(total / radius)
    cursor = 0.0
    for ch in text:
        w = advance(ch) * scale
        mid = cursor + w / 2
        frac = math.degrees(mid / radius)
        if bottom:
            angle = centre + span / 2 - frac
            rot = angle - 90.0
        else:
            angle = centre - span / 2 + frac
            rot = angle + 90.0
        for poly in GLYPHS[ch][1]:
            lines.append(transform(poly, scale, rot, radius, advance(ch) / 2, bottom))
        cursor += w + TRACKING * scale
    return lines


def flat_text(text, cx, baseline, cap_px):
    scale = cap_px / CAP
    x = cx - text_width(text) * scale / 2
    lines = []
    for ch in text:
        for poly in GLYPHS[ch][1]:
            lines.append([(x + px * scale, baseline + (py - CAP) * scale) for px, py in poly])
        x += (advance(ch) + TRACKING) * scale
    return lines


def d(polylines, closed=False):
    parts = []
    for poly in polylines:
        if not poly:
            continue
        head, *rest = poly
        seg = f"M{head[0]:.1f} {head[1]:.1f}" + "".join(f"L{x:.1f} {y:.1f}" for x, y in rest)
        parts.append(seg + ("Z" if closed else ""))
    return "".join(parts)


def circle(r, width, opacity=1.0, dash=None):
    extra = f' stroke-dasharray="{dash}"' if dash else ""
    return f'<circle cx="{C}" cy="{C}" r="{r:.1f}" stroke-width="{width}" opacity="{opacity}"{extra}/>'


def path(polylines, width, opacity=1.0, closed=False, fill=False):
    fill_attr = ' fill="#000" stroke="none"' if fill else ""
    return f'<path d="{d(polylines, closed)}" stroke-width="{width}" opacity="{opacity}"{fill_attr}/>'


def sparkle(cx, cy, r, waist=0.22):
    """A four-point star, filled."""
    w = r * waist
    pts = [(cx, cy - r), (cx + w, cy - w), (cx + r, cy), (cx + w, cy + w), (cx, cy + r), (cx - w, cy + w), (cx - r, cy), (cx - w, cy - w)]
    return f'<path d="{d([pts], closed=True)}" fill="#000" stroke="none"/>'


def dot(cx, cy, r):
    return f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r}" fill="#000" stroke="none"/>'


def scallops(radius, count, depth):
    pts = []
    for i in range(count * 12 + 1):
        a = 2 * math.pi * i / (count * 12)
        r = radius + depth * math.cos(a * count)
        pts.append((C + r * math.cos(a), C + r * math.sin(a)))
    return pts


def polar(r, deg):
    a = math.radians(deg)
    return C + r * math.cos(a), C + r * math.sin(a)


def svg(body):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}" viewBox="0 0 {SIZE} {SIZE}" '
        'fill="none" stroke="#000" stroke-linecap="round" stroke-linejoin="round">'
        + "".join(body)
        + "</svg>\n"
    )


def first_light():
    """A thin double-ring seal: a sun rising over the horizon."""
    body = [circle(120, RING), circle(108, HAIRLINE)]
    body.append(path(arc_text("FIRST LIGHT", 82, 13), LETTER))
    body.append(path(arc_text("ALPHA", 82, 13, bottom=True), LETTER))
    body += [dot(*polar(95, 180), 3), dot(*polar(95, 0), 3)]
    horizon = [[(C - 46, C + 18), (C + 46, C + 18)]]
    sun = [ellipse(C, C + 18, 24, 24, 180, 360)]
    rays = [[polar_at(C, C + 18, 32, a), polar_at(C, C + 18, 44 if i % 2 == 0 else 39, a)] for i, a in enumerate(range(195, 346, 25))]
    body.append(path(horizon + sun + rays, HAIRLINE + 0.8))
    body.append(path([[(C - 30, C + 30), (C + 30, C + 30)], [(C - 16, C + 40), (C + 16, C + 40)]], HAIRLINE, 0.8))
    return svg(body)


def polar_at(cx, cy, r, deg):
    a = math.radians(deg)
    return cx + r * math.cos(a), cy + r * math.sin(a)


def early_supporter():
    """A scalloped seal around a single sparkle."""
    body = [path([scallops(110, 14, 6)], RING - 1, closed=True)]
    body.append(path(arc_text("ELARIS", 80, 15), LETTER))
    body.append(path(arc_text("SUPPORTER", 80, 15, bottom=True), LETTER))
    body += [dot(*polar(90, 180), 3.2), dot(*polar(90, 0), 3.2)]
    body.append(sparkle(C, C, 34))
    return svg(body)


def founding_100():
    """A postal ring of ticks around the numerals."""
    body = [circle(114, HAIRLINE), circle(106, RING)]
    ticks = [[polar(117, a), polar(123, a)] for a in range(0, 360, 10)]
    body.append(path(ticks, HAIRLINE))
    body.append(circle(62, HAIRLINE, 0.9))
    body.append(path(arc_text("FOUNDING", 79, 13), LETTER))
    body.append(path(arc_text("MEMBER", 79, 13, bottom=True), LETTER))
    body.append(path(flat_text("100", C, C + 17, 34), RING - 1))
    body += [sparkle(C - 24, C - 36, 6), sparkle(C, C - 42, 7), sparkle(C + 24, C - 36, 6)]
    return svg(body)


def first_orbit():
    """A ringed planet in a double ring: the public launch."""
    body = [circle(120, RING), circle(110, HAIRLINE)]
    body.append(path(arc_text("FIRST ORBIT", 84, 13, bottom=True), LETTER))
    planet = [ellipse(C, C - 8, 30, 30, 0, 360, 40)]
    body.append(path(planet, HAIRLINE + 1))
    # The ring's near half crosses in front of the planet; its far half hides behind it.
    tilt, cy, planet_r = math.radians(-18), C - 8, 30
    arcs, current = [], []
    for step in range(121):
        a = 2 * math.pi * step / 120
        x, y = 58 * math.cos(a), 16 * math.sin(a)
        px, py = C + x * math.cos(tilt) - y * math.sin(tilt), cy + x * math.sin(tilt) + y * math.cos(tilt)
        hidden = y < 0 and math.hypot(px - C, py - cy) < planet_r + 5
        if hidden:
            if len(current) > 1:
                arcs.append(current)
            current = []
        else:
            current.append((px, py))
    if len(current) > 1:
        arcs.append(current)
    body.append(path(arcs, HAIRLINE + 1))
    body += [sparkle(C + 2, C - 74, 9), sparkle(C - 4, C + 52, 7), dot(C - 58, C - 42, 2.6), dot(C + 60, C + 26, 2.6)]
    return svg(body)


def anniversary_one():
    """A rosette with a crescent moon and the year's numeral."""
    body = [path([scallops(118, 28, 3.2)], HAIRLINE + 1.2, closed=True), circle(104, HAIRLINE)]
    body.append(path(arc_text("ANNIVERSARY", 80, 12), LETTER))
    body.append(path(arc_text("ELARIS", 80, 12, bottom=True), LETTER))
    body += [dot(*polar(92, 180), 3), dot(*polar(92, 0), 3)]
    moon = [ellipse(C - 18, C + 4, 30, 30, 70, 290, 36) + ellipse(C - 6, C + 4, 24, 24, 255, 105, 30)]
    body.append(path(moon, HAIRLINE + 1, closed=True))
    numeral = [[(C + 26, C - 22), (C + 26, C + 30)], [(C + 16, C - 22), (C + 36, C - 22)], [(C + 16, C + 30), (C + 36, C + 30)]]
    body.append(path(numeral, RING - 1.5))
    return svg(body)


def contributor():
    """A perforated postal seal holding a small constellation."""
    body = [circle(118, RING + 1, dash="0.1 13"), circle(106, HAIRLINE)]
    body.append(path(arc_text("CONTRIBUTOR", 82, 12), LETTER))
    body.append(path(arc_text("ELARIS", 82, 12, bottom=True), LETTER))
    body += [dot(*polar(94, 180), 3), dot(*polar(94, 0), 3)]
    stars = [(C - 38, C + 18), (C - 14, C - 16), (C + 16, C + 6), (C + 40, C - 26), (C + 6, C + 38)]
    body.append(path([[stars[0], stars[1], stars[2], stars[3]], [stars[2], stars[4]]], HAIRLINE, 0.85))
    body += [dot(x, y, 5.5 if i in (1, 3) else 4) for i, (x, y) in enumerate(stars)]
    body.append(sparkle(C + 40, C - 26, 12))
    return svg(body)


STAMPS = {
    "first-light": first_light,
    "early-supporter": early_supporter,
    "founding-100": founding_100,
    "first-orbit": first_orbit,
    "anniversary-1": anniversary_one,
    "contributor": contributor,
}


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, draw in STAMPS.items():
        (OUT / f"{name}.svg").write_text(draw())
        print(f"wrote {OUT / name}.svg")


if __name__ == "__main__":
    main()
