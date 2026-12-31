#!/usr/bin/env python3
"""A sheet of six by six from a flipbook's pictures: pack-flipbooks.py <pictures> <sheet>."""

import sys
from pathlib import Path

from PIL import Image

pictures, target = sys.argv[1:]
frames = [Image.open(path) for path in sorted(Path(pictures).glob("*.png"))]
assert len(frames) == 36, f"{len(frames)} pictures in {pictures}"
wide, high = frames[0].size
sheet = Image.new(frames[0].mode, (6 * wide, 6 * high))
for index, frame in enumerate(frames):
    sheet.paste(frame, (index % 6 * wide, index // 6 * high))
method = Image.Quantize.MEDIANCUT
if sheet.mode == "RGBA":
    # Smoke's shade where there is none would eat up the palette.
    *colour, alpha = sheet.split()
    some = alpha.point([255 * (value > 4) for value in range(256)])
    shade = Image.merge("RGB", colour).convert("L")
    shade = Image.composite(shade, Image.new("L", sheet.size, 160), some)
    sheet = Image.merge("RGBA", (shade, shade, shade, alpha))
    method = Image.Quantize.FASTOCTREE
sheet.quantize(256, method=method, dither=Image.Dither.FLOYDSTEINBERG).save(target, optimize=True)
