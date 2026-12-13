#!/usr/bin/env python3
"""Generate the Anjarai app icon as flat vector art.

Writes:
  anjarai.svg       two-colour app icon (indigo tile, saffron mark)
  anjarai-mono.svg  the mark alone in one colour (currentColor), for favicons,
                    menu-bar/template icons and anywhere a single colour is needed

Concept: an anjarai petti (spice box) that is also a storage stack. The open top
holds seven spice cups, one per storage backend. The body is split into bands
like the usual "database" symbol, each with a slot and a status light.

The mark is drawn once as a mask (white = ink, black = cut-out), so both files
share exactly the same geometry. Run assets/icon/build.sh to render PNG/ICNS.
"""

import math
from pathlib import Path

HERE = Path(__file__).parent

INK = "#f4a940"            # saffron
TILE = "#2a1f5c"           # deep indigo

CX = 512
R = 272                    # cylinder radius
SQ = 0.41                  # perspective squash of the ellipses
RY = R * SQ
BODY_H = 288
TOP_Y = 512 - (2 * RY + BODY_H) / 2 + RY   # centre the whole mark vertically
BOT_Y = TOP_Y + BODY_H

RIM = 30                   # width of the box rim around the open top
CUP_RING = 148             # distance of the outer cups from the centre
CUP_R = 54
LIP = 20                   # where the first gap sits below the rim
GAP = 16                   # stroke width of the gaps between bands
BANDS = 3


def arc(y, r=R, ry=RY):
    """Front half of an ellipse centred at (CX, y), left to right via the bottom."""
    return f"M{CX - r:.1f} {y:.1f} A{r:.1f} {ry:.1f} 0 0 0 {CX + r:.1f} {y:.1f}"


def on_arc(y, dx):
    """Point on the front arc centred at y, dx from the centre line."""
    return CX + dx, y + RY * math.sqrt(1 - (dx / R) ** 2)


def mark_mask():
    """The mark as mask content: white is ink, black is cut away."""
    side = (f"M{CX - R:.1f} {TOP_Y:.1f} L{CX - R:.1f} {BOT_Y:.1f} "
            f"A{R:.1f} {RY:.1f} 0 0 0 {CX + R:.1f} {BOT_Y:.1f} L{CX + R:.1f} {TOP_Y:.1f} Z")
    out = [
        '<rect width="1024" height="1024" fill="black"/>',
        f'<path d="{side}" fill="white"/>',
        f'<ellipse cx="{CX}" cy="{TOP_Y:.1f}" rx="{R}" ry="{RY:.1f}" fill="white"/>',
        # the open top: a dark floor with seven cups of spice
        f'<ellipse cx="{CX}" cy="{TOP_Y:.1f}" rx="{R - RIM}" ry="{(R - RIM) * SQ:.1f}" fill="black"/>',
    ]
    cups = [(0.0, 0.0)] + [
        (CUP_RING * math.cos(math.radians(-90 + 60 * i)), CUP_RING * math.sin(math.radians(-90 + 60 * i)))
        for i in range(6)
    ]
    for dx, dy in cups:
        out.append(f'<ellipse cx="{CX + dx:.1f}" cy="{TOP_Y + dy * SQ:.1f}" '
                   f'rx="{CUP_R}" ry="{CUP_R * SQ:.1f}" fill="white"/>')

    # gaps that split the body into a lid lip and three storage bands
    seg = (BODY_H - LIP) / BANDS
    for i in range(BANDS):
        out.append(f'<path d="{arc(TOP_Y + LIP + seg * i)}" fill="none" '
                   f'stroke="black" stroke-width="{GAP}"/>')

    # a slot and a status light on each band
    for i in range(BANDS):
        yc = TOP_Y + LIP + seg * (i + 0.5) + GAP / 4
        x0, y0 = on_arc(yc, -R * 0.66)
        xm, ym = on_arc(yc, -R * 0.42)
        x1, y1 = on_arc(yc, -R * 0.16)
        out.append(f'<path d="M{x0:.1f} {y0:.1f} Q{xm:.1f} {ym + 5:.1f} {x1:.1f} {y1:.1f}" '
                   f'fill="none" stroke="black" stroke-width="14" stroke-linecap="round"/>')
        lx, ly = on_arc(yc, R * 0.52)
        out.append(f'<circle cx="{lx:.1f}" cy="{ly:.1f}" r="13" fill="black"/>')
    return "\n    ".join(out)


def svg(body, defs=""):
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <title>Anjarai</title>
  <defs>
    <mask id="mark" maskUnits="userSpaceOnUse" x="0" y="0" width="1024" height="1024">
    {mark_mask()}
    </mask>{defs}
  </defs>
  {body}
</svg>
"""


def main():
    icon = svg(
        f'<rect x="100" y="100" width="824" height="824" rx="186" fill="{TILE}"/>\n'
        f'  <rect width="1024" height="1024" fill="{INK}" mask="url(#mark)"/>')
    (HERE / "anjarai.svg").write_text(icon)

    # Single colour: crop to the mark and follow the surrounding text colour.
    pad = 24
    top, bottom = TOP_Y - RY - pad, BOT_Y + RY + pad
    left, width = CX - R - pad, 2 * (R + pad)
    mono = svg('<rect width="1024" height="1024" fill="currentColor" mask="url(#mark)"/>').replace(
        'viewBox="0 0 1024 1024" width="1024" height="1024"',
        f'viewBox="{left:.0f} {top:.0f} {width:.0f} {bottom - top:.0f}"')
    (HERE / "anjarai-mono.svg").write_text(mono)
    print("wrote anjarai.svg, anjarai-mono.svg")


if __name__ == "__main__":
    main()
