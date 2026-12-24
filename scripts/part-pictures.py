#!/usr/bin/env python3
"""parts.png for the Workshop from the rendered sheet: brighter, and with a palette."""

import sys

from PIL import Image

source, target = sys.argv[1:]
sheet = Image.open(source).convert("RGBA")
red, green, blue, alpha = sheet.split()
# The kit's dark metal reads on a dark card.
lift = [min(255, round(255 * (value / 255) ** 0.78)) for value in range(256)]
# A lamp's faint halo would band in 256 colours: only its bright middle stays.
alpha = alpha.point([max(0, round((value - 60) * 255 / 195)) for value in range(256)])
shown = alpha.point([255 if value else 0 for value in range(256)])
black = Image.new("L", sheet.size)
colours = [
    Image.composite(channel.point(lift), black, shown) for channel in (red, green, blue)
]
Image.merge("RGBA", (*colours, alpha)).quantize(
    256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.FLOYDSTEINBERG
).save(target, optimize=True)
