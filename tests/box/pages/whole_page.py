#!/usr/bin/python3 -I
"""whole_page.py PICTURE PAGE [part]: says whether the long picture has every row
of the page once and in the right order. With "part", only some of them, but
also in the right order."""
import sys

from PIL import Image

taken = Image.open(sys.argv[1]).convert("L")
page = Image.open(sys.argv[2]).convert("L")
# Without the scroll bar at the right.
wide = 560


def lines(picture, left):
    data = picture.crop((left, 0, left + wide, picture.height)).tobytes()
    return [data[at:at + wide] for at in range(0, len(data), wide)]


part = len(sys.argv) > 3
best = (0, 0, 0)
# A part can start inside the page, and a window can have an edge.
for inside in range(40) if part else range(-3, 1):
    wanted = lines(page, max(inside, 0))
    seen = lines(taken, max(-inside, 0))
    for top in range(min(140, len(seen))):
        for start in range(len(wanted) - 60) if part and top == 0 else (0,):
            if seen[top:top + 60] != wanted[start:start + 60]:
                continue
            same = 0
            while top + same < len(seen) and start + same < len(wanted) and seen[top + same] == wanted[start + same]:
                same += 1
            best = max(best, (same, top, start))
same, top, start = best
right = same > 60 and top + same + 30 > taken.height if part else same == page.height
print("OK" if right else "WRONG", f"{same} of {page.height} rows from {start} on, {top} above and {taken.height - top - same} below, {taken.size}")
