#!/usr/bin/env python3
"""Generate the detailed (illustrated) Anjarai icon: assets/icon/anjarai-detailed.svg.

The app icon itself is the flat two-colour version from make_svg.py.

Concept: an anjarai petti (Tamil spice box) that is also a storage cylinder.
The open top shows seven cups of spices, one per storage backend. The copper
body below is banded like the classic "database" symbol, with a status light
on each band, so the icon reads as both spice box and storage at any size.

Run:  python3 assets/icon/make_detailed_svg.py   (then assets/icon/build.sh for PNG/ICNS)
"""

import math
import random
from pathlib import Path

OUT = Path(__file__).with_name("anjarai-detailed.svg")
rng = random.Random(7)  # deterministic textures

CX, CY = 512, 528          # tray centre
TRAY_R = 322               # outer copper rim
FLOOR_R = 296              # inner floor
RING_R = 190               # distance of outer cups from centre

# 3/4 view: the top-down tray above is squashed into an ellipse that sits on
# top of a banded copper cylinder.
SCALE = 0.9                # tray size on the canvas
SQUASH = 0.46              # vertical foreshortening of the top
R = TRAY_R * SCALE         # cylinder radius on canvas
RY = R * SQUASH            # radius of the top/bottom ellipses
TOP_Y = 395                # centre of the top ellipse
BODY_H = 270               # cylinder height
BANDS = 3                  # storage "platters"
CUP_R = 89                 # cup outer radius (rim)
SPICE_R = 74               # visible spice surface


def cups():
    """(x, y) of the centre cup followed by the six ring cups, clockwise from top."""
    pts = [(CX, CY)]
    for i in range(6):
        a = math.radians(-90 + 60 * i)
        pts.append((CX + RING_R * math.cos(a), CY + RING_R * math.sin(a)))
    return pts


# ---- spice textures ----------------------------------------------------------
# Each returns SVG for the spice surface of a cup centred at (x, y).

def scatter(x, y, n, radius=SPICE_R - 6):
    """Uniform random points inside a disc."""
    for _ in range(n):
        r = radius * math.sqrt(rng.random())
        t = rng.random() * math.tau
        yield x + r * math.cos(t), y + r * math.sin(t), rng.random() * 180


def powder(x, y, light, mid, dark, cid):
    return f"""
    <circle cx="{x:.1f}" cy="{y:.1f}" r="{SPICE_R}" fill="url(#{cid}-g)"/>
    <radialGradient id="{cid}-g" cx="42%" cy="38%" r="70%">
      <stop offset="0" stop-color="{light}"/><stop offset=".55" stop-color="{mid}"/>
      <stop offset="1" stop-color="{dark}"/></radialGradient>
    <g clip-path="url(#{cid}-clip)">
      <rect x="{x-SPICE_R:.1f}" y="{y-SPICE_R:.1f}" width="{2*SPICE_R}" height="{2*SPICE_R}"
            filter="url(#grain)" opacity=".55"/>
    </g>"""


def seeds(x, y, base, seed_fill, n, rx, ry, highlight, cid):
    out = [f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{SPICE_R}" fill="{base}"/>',
           f'<g clip-path="url(#{cid}-clip)">']
    for sx, sy, rot in scatter(x, y, n, SPICE_R):
        out.append(
            f'<ellipse cx="{sx:.1f}" cy="{sy:.1f}" rx="{rx}" ry="{ry}" '
            f'transform="rotate({rot:.0f} {sx:.1f} {sy:.1f})" fill="{seed_fill}" '
            f'stroke="rgba(0,0,0,.35)" stroke-width=".8"/>')
        if highlight:
            out.append(f'<circle cx="{sx-rx*.35:.1f}" cy="{sy-ry*.35:.1f}" r="{max(rx,ry)*.28:.1f}" '
                       f'fill="{highlight}"/>')
    out.append("</g>")
    return "\n".join(out)


def cloves(x, y, cid):
    out = [f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{SPICE_R}" fill="#3a1c0d"/>',
           f'<g clip-path="url(#{cid}-clip)">']
    for sx, sy, rot in scatter(x, y, 78, SPICE_R + 4):
        out.append(
            f'<g transform="rotate({rot*2:.0f} {sx:.1f} {sy:.1f})">'
            f'<rect x="{sx-14:.1f}" y="{sy-3:.1f}" width="26" height="6" rx="3" fill="url(#clove)"'
            f' stroke="#1e0d05" stroke-width=".8"/>'
            + "".join(
                f'<circle cx="{sx+13+dx:.1f}" cy="{sy+dy:.1f}" r="3.4" fill="#8c4a22" stroke="#1e0d05" stroke-width=".7"/>'
                for dx, dy in ((0, -3.2), (0, 3.2), (-3.2, 0), (3.2, 0)))
            + f'<circle cx="{sx+13:.1f}" cy="{sy:.1f}" r="2.6" fill="#b06a38"/>'
            f'</g>')
    out.append("</g>")
    return "\n".join(out)


def cinnamon(x, y, cid):
    out = [f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{SPICE_R}" fill="#4a2312"/>',
           f'<g clip-path="url(#{cid}-clip)">']
    sticks = [(-30, -22, 18), (-8, 8, -12), (18, -14, 32), (-26, 32, 24), (24, 30, -28), (2, -42, 6)]
    for dx, dy, rot in sticks:
        sx, sy = x + dx, y + dy
        out.append(
            f'<g transform="rotate({rot} {sx:.1f} {sy:.1f})">'
            f'<rect x="{sx-44:.1f}" y="{sy-10:.1f}" width="88" height="20" rx="9" fill="url(#cinnamon)"/>'
            f'<path d="M{sx-40:.1f} {sy-2:.1f} H{sx+40:.1f}" stroke="#5a2a12" stroke-width="2.2" opacity=".7"/>'
            f'<ellipse cx="{sx+44:.1f}" cy="{sy:.1f}" rx="5" ry="10" fill="#7a3d1c" stroke="#3a1a0a" stroke-width="1.2"/>'
            f'</g>')
    out.append("</g>")
    return "\n".join(out)


def cup(x, y, cid, spice_svg):
    return f"""
  <g>
    <clipPath id="{cid}-clip"><circle cx="{x:.1f}" cy="{y:.1f}" r="{SPICE_R}"/></clipPath>
    <!-- cup shadow on the tray floor -->
    <circle cx="{x+6:.1f}" cy="{y+10:.1f}" r="{CUP_R}" fill="#000" opacity=".38" filter="url(#soft)"/>
    <!-- polished rim -->
    <circle cx="{x:.1f}" cy="{y:.1f}" r="{CUP_R}" fill="url(#cupRim)"/>
    <circle cx="{x:.1f}" cy="{y:.1f}" r="{CUP_R-1.5}" fill="none" stroke="url(#rimShine)" stroke-width="3"/>
    <circle cx="{x:.1f}" cy="{y:.1f}" r="{SPICE_R+5}" fill="#2b1309"/>
    {spice_svg}
    <!-- inner wall shadow: makes the spice sit *inside* the cup -->
    <circle cx="{x:.1f}" cy="{y:.1f}" r="{SPICE_R}" fill="url(#innerShade)"/>
  </g>"""


def arc(y, r=R, ry=RY):
    """Front half of an ellipse centred at (CX, y), left to right via the bottom."""
    return f"M{CX-r:.1f} {y:.1f} A{r:.1f} {ry:.1f} 0 0 0 {CX+r:.1f} {y:.1f}"


def on_arc(y, dx):
    """Point on the front arc centred at y, dx from the centre line."""
    return CX + dx, y + RY * math.sqrt(1 - (dx / R) ** 2)


def cylinder():
    bot = TOP_Y + BODY_H
    seg = BODY_H / BANDS
    side = (f"M{CX-R:.1f} {TOP_Y} L{CX-R:.1f} {bot} "
            f"A{R:.1f} {RY:.1f} 0 0 0 {CX+R:.1f} {bot} L{CX+R:.1f} {TOP_Y} Z")
    out = [
        # contact shadow on the tile
        f'<ellipse cx="{CX}" cy="{bot+RY-6:.1f}" rx="{R*1.02:.1f}" ry="46" fill="#000" '
        f'opacity=".55" filter="url(#soft)"/>',
        f'<ellipse cx="{CX}" cy="{bot+RY+26:.1f}" rx="{R*1.1:.1f}" ry="60" fill="#000" '
        f'opacity=".3" filter="url(#trayBlur)"/>',
        f'<path d="{side}" fill="url(#body)"/>',
        f'<path d="{side}" fill="url(#bodyFade)"/>',
    ]
    # grooves between the storage bands
    for i in range(1, BANDS):
        y = TOP_Y + seg * i
        out.append(f'<path d="{arc(y)}" fill="none" stroke="#2e0f03" stroke-width="7" opacity=".85"/>')
        out.append(f'<path d="{arc(y + 6)}" fill="none" stroke="#ffd2a6" stroke-width="2.5" opacity=".45"/>')
    # bottom lip highlight
    out.append(f'<path d="{arc(bot - 4)}" fill="none" stroke="#ffd2a6" stroke-width="2" opacity=".25"/>')
    # status lights: one per band, in spice colours
    leds = ["#7df08a", "#ffd447", "#ff6a4a"]
    for i, colour in enumerate(leds):
        yc = TOP_Y + seg * (i + 0.5)
        for j, (dx, dim) in enumerate(((R * .5, 1), (R * .62, .35))):
            x, y = on_arc(yc, dx)
            fill = colour if j == 0 else "#2e0f03"
            out.append(f'<ellipse cx="{x:.1f}" cy="{y:.1f}" rx="{13 if j == 0 else 9}" ry="{10 if j == 0 else 7}" '
                       f'fill="{fill}" opacity="{dim}"/>')
            if j == 0:
                out.append(f'<ellipse cx="{x:.1f}" cy="{y:.1f}" rx="28" ry="20" fill="{colour}" '
                           f'opacity=".35" filter="url(#soft)"/>')
                out.append(f'<ellipse cx="{x-3:.1f}" cy="{y-3:.1f}" rx="10" ry="8" fill="url(#led)"/>')
        # a short drive-bay slot on the left of each band
        x0, y0 = on_arc(yc, -R * .62)
        x1, y1 = on_arc(yc, -R * .18)
        out.append(f'<path d="M{x0:.1f} {y0:.1f} Q{CX-R*.4:.1f} {on_arc(yc, -R*.4)[1]+6:.1f} {x1:.1f} {y1:.1f}" '
                   f'fill="none" stroke="#2e0f03" stroke-width="9" stroke-linecap="round" opacity=".55"/>')
    return "\n".join(out)


def build():
    pts = cups()
    # centre, then clockwise from top
    spices = [
        ("cumin",     lambda x, y, c: seeds(x, y, "#5e5540", "#a69a72", 150, 6.5, 2.4, None, c)),
        ("chilli",    lambda x, y, c: powder(x, y, "#ff5a3c", "#e2261a", "#9c120b", c)),
        ("cloves",    cloves),
        ("coriander", lambda x, y, c: seeds(x, y, "#7a6a3e", "#d6bf7e", 70, 7.4, 7.4, "rgba(255,248,220,.5)", c)),
        ("turmeric",  lambda x, y, c: powder(x, y, "#ffd447", "#f6a91a", "#c97806", c)),
        ("mustard",   lambda x, y, c: seeds(x, y, "#1d1212", "#3a2422", 120, 4.6, 4.6, "rgba(255,220,200,.35)", c)),
        ("cinnamon",  cinnamon),
    ]
    cups_svg = "\n".join(
        cup(x, y, name, fn(x, y, name)) for (x, y), (name, fn) in zip(pts, spices)
    )

    # Brass spoon resting from the turmeric cup towards the lower right.
    # Brass spoon: bowl resting in the turmeric cup, handle across the coriander.
    bx, by = pts[4][0] + 4, pts[4][1] - 2
    spoon = f"""
  <g transform="translate({bx:.1f} {by:.1f}) rotate(-38)">
    <g filter="url(#spoonShadow)">
      <rect x="34" y="-11" width="222" height="22" rx="11" fill="url(#brass)"/>
      <circle cx="262" cy="0" r="24" fill="url(#brass)"/>
      <ellipse cx="0" cy="0" rx="54" ry="40" fill="url(#brass)"/>
    </g>
    <circle cx="262" cy="0" r="10" fill="#2b1309"/>
    <circle cx="262" cy="0" r="18" fill="none" stroke="#fff3b8" stroke-width="3" opacity=".55"
            stroke-dasharray="34 200" transform="rotate(200 262 0)"/>
    <ellipse cx="2" cy="2" rx="43" ry="30" fill="url(#bowl)"/>
    <!-- a little turmeric in the spoon -->
    <ellipse cx="6" cy="6" rx="30" ry="19" fill="#f2a516" opacity=".9"/>
    <ellipse cx="6" cy="6" rx="30" ry="19" fill="url(#bowlPowder)"/>
    <ellipse cx="-16" cy="-12" rx="16" ry="7" fill="#fffbe0" opacity=".7"/>
    <rect x="48" y="-6" width="196" height="4.5" rx="2.2" fill="#fff8d0" opacity=".65"/>
  </g>"""

    body = cylinder()
    top_view = f"""
    <g transform="translate({CX} {TOP_Y}) scale({SCALE} {SCALE*SQUASH}) translate({-CX} {-CY})">
      <circle cx="{CX}" cy="{CY}" r="{TRAY_R}" fill="url(#copper)"/>
      <circle cx="{CX}" cy="{CY}" r="{TRAY_R-2}" fill="none" stroke="url(#rimLight)" stroke-width="5"/>
      <circle cx="{CX}" cy="{CY}" r="{FLOOR_R}" fill="url(#floor)"/>
      <circle cx="{CX}" cy="{CY}" r="{FLOOR_R}" fill="none" stroke="#2a1006" stroke-width="4" opacity=".6"/>
{cups_svg}
{spoon}
    </g>"""

    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <title>Anjarai</title>
  <defs>
    <!-- macOS-style background squircle -->
    <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#3a2d6e"/><stop offset=".55" stop-color="#221a48"/>
      <stop offset="1" stop-color="#130e2b"/></linearGradient>
    <radialGradient id="glow" cx="50%" cy="52%" r="50%">
      <stop offset="0" stop-color="#ffb35c" stop-opacity=".55"/>
      <stop offset=".6" stop-color="#ff8a3d" stop-opacity=".12"/>
      <stop offset="1" stop-color="#ff8a3d" stop-opacity="0"/></radialGradient>
    <linearGradient id="bgSheen" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#fff" stop-opacity=".16"/>
      <stop offset=".4" stop-color="#fff" stop-opacity="0"/></linearGradient>

    <!-- copper tray -->
    <linearGradient id="copper" x1=".15" y1=".05" x2=".85" y2=".95">
      <stop offset="0" stop-color="#ffd0a1"/><stop offset=".25" stop-color="#e98d4f"/>
      <stop offset=".6" stop-color="#b45a26"/><stop offset="1" stop-color="#6a2c10"/></linearGradient>
    <radialGradient id="floor" cx="45%" cy="40%" r="65%">
      <stop offset="0" stop-color="#8a4420"/><stop offset=".7" stop-color="#5a2a12"/>
      <stop offset="1" stop-color="#3a1808"/></radialGradient>
    <linearGradient id="rimLight" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#fff" stop-opacity=".85"/>
      <stop offset=".35" stop-color="#fff" stop-opacity="0"/>
      <stop offset=".8" stop-color="#000" stop-opacity="0"/>
      <stop offset="1" stop-color="#000" stop-opacity=".45"/></linearGradient>

    <!-- cups -->
    <linearGradient id="cupRim" x1=".1" y1="0" x2=".9" y2="1">
      <stop offset="0" stop-color="#ffe0bf"/><stop offset=".3" stop-color="#e2955c"/>
      <stop offset=".7" stop-color="#9a4a1e"/><stop offset="1" stop-color="#5a240c"/></linearGradient>
    <linearGradient id="rimShine" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#fff" stop-opacity=".9"/>
      <stop offset=".45" stop-color="#fff" stop-opacity="0"/></linearGradient>
    <radialGradient id="innerShade" cx="58%" cy="64%" r="62%">
      <stop offset=".72" stop-color="#000" stop-opacity="0"/>
      <stop offset="1" stop-color="#000" stop-opacity=".55"/></radialGradient>

    <!-- spices -->
    <linearGradient id="clove" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#9a552a"/><stop offset="1" stop-color="#4e2410"/></linearGradient>
    <linearGradient id="cinnamon" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#d2874f"/><stop offset=".5" stop-color="#a5552a"/>
      <stop offset="1" stop-color="#6e3416"/></linearGradient>

    <!-- brass spoon -->
    <linearGradient id="brass" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#fff0a8"/><stop offset=".45" stop-color="#e6b93c"/>
      <stop offset="1" stop-color="#9a6a0e"/></linearGradient>
    <radialGradient id="bowlPowder" cx="45%" cy="40%" r="60%">
      <stop offset="0" stop-color="#ffd24a" stop-opacity=".9"/>
      <stop offset="1" stop-color="#c97806" stop-opacity=".9"/></radialGradient>
    <radialGradient id="bowl" cx="40%" cy="35%" r="70%">
      <stop offset="0" stop-color="#f7d462"/><stop offset=".7" stop-color="#c38f1c"/>
      <stop offset="1" stop-color="#8a5c08"/></radialGradient>

    <!-- cylinder body: metal lit from the upper left -->
    <linearGradient id="body" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="#4a1a06"/><stop offset=".14" stop-color="#9a4a1e"/>
      <stop offset=".3" stop-color="#ffc896"/><stop offset=".42" stop-color="#e98d4f"/>
      <stop offset=".72" stop-color="#9a4319"/><stop offset="1" stop-color="#3e1404"/></linearGradient>
    <linearGradient id="bodyFade" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#000" stop-opacity="0"/>
      <stop offset="1" stop-color="#000" stop-opacity=".28"/></linearGradient>
    <radialGradient id="led" cx="50%" cy="50%" r="50%">
      <stop offset="0" stop-color="#fff" stop-opacity=".95"/>
      <stop offset=".35" stop-color="#fff" stop-opacity="0"/></radialGradient>

    <filter id="grain" x="0" y="0" width="100%" height="100%">
      <feTurbulence type="fractalNoise" baseFrequency="1.4" numOctaves="2" seed="11"/>
      <feColorMatrix type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 -2.2 1.25"/>
    </filter>
    <filter id="soft" x="-20%" y="-20%" width="140%" height="140%">
      <feGaussianBlur stdDeviation="7"/></filter>
    <filter id="trayBlur" x="-30%" y="-100%" width="160%" height="300%">
      <feGaussianBlur stdDeviation="22"/></filter>
    <filter id="trayShadow" x="-20%" y="-20%" width="140%" height="150%">
      <feGaussianBlur in="SourceAlpha" stdDeviation="18"/>
      <feOffset dy="22"/><feComponentTransfer><feFuncA type="linear" slope=".6"/></feComponentTransfer>
      <feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge></filter>
    <filter id="spoonShadow" x="-20%" y="-60%" width="140%" height="260%">
      <feGaussianBlur in="SourceAlpha" stdDeviation="6"/>
      <feOffset dx="6" dy="12"/><feComponentTransfer><feFuncA type="linear" slope=".55"/></feComponentTransfer>
      <feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge></filter>
    <filter id="iconShadow" x="-10%" y="-10%" width="120%" height="125%">
      <feGaussianBlur in="SourceAlpha" stdDeviation="12"/>
      <feOffset dy="10"/><feComponentTransfer><feFuncA type="linear" slope=".35"/></feComponentTransfer>
      <feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge></filter>
    <clipPath id="squircle"><rect x="100" y="100" width="824" height="824" rx="186"/></clipPath>
  </defs>

  <!-- background tile -->
  <g filter="url(#iconShadow)">
    <rect x="100" y="100" width="824" height="824" rx="186" fill="url(#bg)"/>
  </g>
  <g clip-path="url(#squircle)">
    <circle cx="{CX}" cy="{CY}" r="440" fill="url(#glow)"/>
    <rect x="100" y="100" width="824" height="824" fill="url(#bgSheen)"/>

{body}
{top_view}
  </g>
  <!-- crisp edge highlight on the tile -->
  <rect x="101.5" y="101.5" width="821" height="821" rx="185" fill="none"
        stroke="#fff" stroke-opacity=".10" stroke-width="3"/>
</svg>
"""


if __name__ == "__main__":
    OUT.write_text(build())
    print(f"wrote {OUT}")
