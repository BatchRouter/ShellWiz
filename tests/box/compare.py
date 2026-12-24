#!/usr/bin/python3 -I
"""Compares pictures and fails when they differ.

compare.py OLD NEW [--out FOLDER] [--ignore FILE]
    OLD and NEW are two pictures, or two folders with pictures of the same names.
compare.py --areas PICTURE X,Y,W,H X,Y,W,H [--out FOLDER]
    Areas of one picture must look the same as the first one, apart from how
    corners are smoothed.

A difference is saved as a picture: grey where nothing changed, red where it did.
The file for --ignore has lines such as "sound-2 1300 850 140 50": a picture name,
or * for all, and an area that may change, such as the clock.
"""
import argparse
import pathlib
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter

# Rounding in a graphics driver can move a colour by a step or two.
STEPS = 3
# Two programs smooth corners in their own way. After a slight blur only a
# moved, missing or differently coloured line still stands out.
SOFT_STEPS = 24


def changed(old, new, soft):
    """A mask of the pixels that differ."""
    if soft:
        old, new = (picture.filter(ImageFilter.BoxBlur(1)) for picture in (old, new))
    red, green, blue = ImageChops.difference(old, new).split()
    most = ImageChops.lighter(ImageChops.lighter(red, green), blue)
    return most.point(lambda value: 255 if value > (SOFT_STEPS if soft else STEPS) else 0)


def compare(name, old, new, ignored, out, soft=False):
    if old.size != new.size:
        print(f"DIFFERENT SIZE: {name} {old.size} {new.size}")
        return False
    mask = changed(old, new, soft)
    draw = ImageDraw.Draw(mask)
    for x, y, width, height in ignored:
        draw.rectangle((x, y, x + width - 1, y + height - 1), fill=0)
    box = mask.getbbox()
    if box is None:
        return True
    count = mask.histogram()[255]
    print(f"DIFFERENT: {name}, {count} pixels in {box[0]},{box[1]} to {box[2]},{box[3]}")
    if out:
        out.mkdir(parents=True, exist_ok=True)
        grey = new.convert("L").point(lambda value: 60 + value // 3).convert("RGB")
        grey.paste((255, 40, 40), mask=mask)
        grey.save(out / f"{name}.png")
    return False


def load(path):
    with Image.open(path) as picture:
        return picture.convert("RGB")


def read_ignored(path):
    areas = {}
    for line in path.read_text().splitlines() if path else []:
        words = line.split("#")[0].split()
        if words:
            areas.setdefault(words[0], []).append(tuple(map(int, words[1:5])))
    return areas


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("items", nargs="+")
    parser.add_argument("--areas", action="store_true")
    parser.add_argument("--out", type=pathlib.Path)
    parser.add_argument("--ignore", type=pathlib.Path)
    options = parser.parse_args()
    if options.areas:
        path, *areas = options.items
        picture = load(path)
        parts = []
        for area in areas:
            x, y, width, height = map(int, area.split(","))
            parts.append(picture.crop((x, y, x + width, y + height)))
        name = pathlib.Path(path).stem
        same = [compare(f"{name}-area{n}", parts[0], part, [], options.out, soft=True) for n, part in enumerate(parts[1:], 2)]
        sys.exit(not all(same))
    old, new = map(pathlib.Path, options.items)
    ignored = read_ignored(options.ignore)
    if old.is_file():
        names = [old.stem]
        files = [(old, new)]
    else:
        names = sorted({p.stem for p in old.glob("*.png")} | {p.stem for p in new.glob("*.png")})
        files = [(old / f"{name}.png", new / f"{name}.png") for name in names]
    good = bool(files)
    for name, (before, after) in zip(names, files):
        missing = [str(p.parent) for p in (before, after) if not p.exists()]
        if missing:
            print(f"MISSING: {name} in {', '.join(missing)}")
            good = False
            continue
        good &= compare(name, load(before), load(after), ignored.get("*", []) + ignored.get(name, []), options.out)
    print(f"{len(files)} pictures compared, {'all the same' if good else 'not all the same'}")
    sys.exit(not good)


if __name__ == "__main__":
    main()
