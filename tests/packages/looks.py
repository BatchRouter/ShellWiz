"""Fails when the picture of a screen (xwd) is empty: looks.py <picture>"""

import struct
import sys
from collections import Counter
from pathlib import Path

data = Path(sys.argv[1]).read_bytes()
head = struct.unpack(">25I", data[:100])
size, width, height, line, colors = head[0], head[4], head[5], head[12], head[19]
start = size + colors * 12
pixels = data[start : start + line * height]
seen = Counter(pixels[at : at + 4] for at in range(0, len(pixels), 4))
most = seen.most_common(1)[0][1] / max(1, width * height)
print(f"{len(seen)} colors, the most used one covers {most:.0%}")
sys.exit(0 if len(seen) > 100 and most < 0.98 else "The window is empty.")
