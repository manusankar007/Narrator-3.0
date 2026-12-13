#!/usr/bin/env python3
"""Generates the Narrator logo (assets/logo.svg + PNG/ICO sizes).  pip install cairosvg pillow
The mark is an "N" made of three things the app is about: a book spine (left stem), a sound wave
(the diagonal) and a bookmark (right stem), on a frosted-glass squircle in the Slate Night palette."""
import io, math, os
import cairosvg
from PIL import Image

OUT = os.path.join(os.path.dirname(__file__), "..", "assets")
S = 1024

def wave_path(p0, p1, amp, cycles, steps=160):
    (x0, y0), (x1, y1) = p0, p1
    dx, dy = x1 - x0, y1 - y0
    L = math.hypot(dx, dy)
    nx, ny = -dy / L, dx / L
    pts = []
    for i in range(steps + 1):
        t = i / steps
        env = math.sin(math.pi * t) ** 0.8          # silent at both ends, like a burst of audio
        off = amp * env * math.sin(2 * math.pi * cycles * t)
        pts.append((x0 + dx * t + nx * off, y0 + dy * t + ny * off))
    return pts

def d(pts, dy=0.0, dx=0.0):
    return "M" + " L".join(f"{x + dx:.1f},{y + dy:.1f}" for x, y in pts)

ribbon = wave_path((333, 336), (697, 690), amp=34, cycles=3.0)

bars = []
N, x0, pitch, bw = 6, 398.0, 45.0, 35.0
PATTERN = [0.80, 1.22, 0.92, 1.30, 0.86, 1.10]  # relative bar lengths, like a spoken phrase
for i in range(N):
    t = i / (N - 1)
    cx = x0 + i * pitch
    cy = 372 + t * 280                      # diagonal from the spine's top to the bookmark's bottom
    h = 150 * PATTERN[i]
    y = cy - h / 2
    bars.append(
        f'  <rect x="{cx - bw/2:.1f}" y="{y + 12:.1f}" width="{bw}" height="{h:.1f}" rx="{bw/2}" fill="#0a0f1f" fill-opacity="0.35"/>\n'
        f'  <rect x="{cx - bw/2:.1f}" y="{y:.1f}" width="{bw}" height="{h:.1f}" rx="{bw/2}" fill="url(#wave)"/>\n'
        f'  <rect x="{cx - bw/2 + 5:.1f}" y="{y + 8:.1f}" width="5" height="{h - 16:.1f}" rx="2.5" fill="#ffffff" fill-opacity="0.42"/>')
BARS = "\n".join(bars)

svg = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {S} {S}" width="{S}" height="{S}">
  <defs>
    <linearGradient id="slab" x1="0.15" y1="0" x2="0.85" y2="1">
      <stop offset="0" stop-color="#34405e"/><stop offset="0.55" stop-color="#1c2640"/><stop offset="1" stop-color="#0d1427"/>
    </linearGradient>
    <radialGradient id="glowA" cx="0.22" cy="0.12" r="0.75">
      <stop offset="0" stop-color="#818cf8" stop-opacity="0.55"/><stop offset="1" stop-color="#818cf8" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="glowB" cx="0.85" cy="0.95" r="0.7">
      <stop offset="0" stop-color="#a78bfa" stop-opacity="0.38"/><stop offset="1" stop-color="#a78bfa" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="sheen" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff" stop-opacity="0.30"/><stop offset="1" stop-color="#ffffff" stop-opacity="0"/>
    </linearGradient>
    <linearGradient id="rim" x1="0.2" y1="0" x2="0.8" y2="1">
      <stop offset="0" stop-color="#ffffff" stop-opacity="0.75"/><stop offset="0.45" stop-color="#ffffff" stop-opacity="0.10"/>
      <stop offset="1" stop-color="#c7d2fe" stop-opacity="0.40"/>
    </linearGradient>
    <linearGradient id="wave" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#c7d2fe"/><stop offset="0.5" stop-color="#818cf8"/><stop offset="1" stop-color="#a78bfa"/>
    </linearGradient>
    <linearGradient id="spine" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#e0e7ff"/><stop offset="1" stop-color="#818cf8"/>
    </linearGradient>
    <linearGradient id="mark" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#fcd98a"/><stop offset="1" stop-color="#e8a849"/>
    </linearGradient>
    <clipPath id="sq"><rect x="112" y="112" width="800" height="800" rx="228"/></clipPath>
  </defs>

  <!-- glass slab -->
  <rect x="112" y="112" width="800" height="800" rx="228" fill="url(#slab)"/>
  <g clip-path="url(#sq)">
    <rect x="112" y="112" width="800" height="800" fill="url(#glowA)"/>
    <rect x="112" y="112" width="800" height="800" fill="url(#glowB)"/>
    <ellipse cx="512" cy="150" rx="470" ry="250" fill="url(#sheen)"/>
  </g>
  <rect x="113.5" y="113.5" width="797" height="797" rx="226.5" fill="none" stroke="url(#rim)" stroke-width="3"/>

  <!-- sound wave (the N's diagonal): audio bars whose centres step down the diagonal -->
{BARS}

  <!-- left stem: book spine with page bands -->
  <rect x="292" y="296" width="82" height="432" rx="20" fill="#0a0f1f" fill-opacity="0.35" transform="translate(0 14)"/>
  <rect x="292" y="296" width="82" height="432" rx="20" fill="url(#spine)"/>
  <rect x="292" y="296" width="82" height="432" rx="20" fill="none" stroke="#ffffff" stroke-opacity="0.45" stroke-width="2.5"/>
  <rect x="292" y="352" width="82" height="9" fill="#3b3f8f" fill-opacity="0.55"/>
  <rect x="292" y="664" width="82" height="9" fill="#3b3f8f" fill-opacity="0.55"/>
  <rect x="306" y="312" width="9" height="400" rx="4.5" fill="#ffffff" fill-opacity="0.55"/>

  <!-- right stem: bookmark ribbon with a swallow-tail notch -->
  <path d="M650,310 a22,22 0 0 1 22,-22 h46 a22,22 0 0 1 22,22 V736 L695,682 L650,736 Z" fill="#0a0f1f" fill-opacity="0.35" transform="translate(0 14)"/>
  <path d="M650,310 a22,22 0 0 1 22,-22 h46 a22,22 0 0 1 22,22 V736 L695,682 L650,736 Z" fill="url(#mark)"/>
  <path d="M650,310 a22,22 0 0 1 22,-22 h46 a22,22 0 0 1 22,22 V736 L695,682 L650,736 Z" fill="none" stroke="#ffffff" stroke-opacity="0.5" stroke-width="2.5"/>
  <rect x="664" y="304" width="9" height="360" rx="4.5" fill="#ffffff" fill-opacity="0.5"/>
</svg>'''

os.makedirs(OUT, exist_ok=True)
open(os.path.join(OUT, "logo.svg"), "w").write(svg)
big = Image.open(io.BytesIO(cairosvg.svg2png(bytestring=svg.encode(), output_width=1024, output_height=1024))).convert("RGBA")
# Tight crop to the squircle (plus a hair of margin) so small sizes aren't mostly padding.
box = (96, 96, 928, 928)
mark = big.crop(box)
for n in (512, 256, 128, 64, 32):
    mark.resize((n, n), Image.LANCZOS).save(os.path.join(OUT, f"icon-{n}.png"))
mark.resize((256, 256), Image.LANCZOS).save(os.path.join(OUT, "icon.png"))
mark.save(os.path.join(OUT, "icon.ico"), sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("ok")
