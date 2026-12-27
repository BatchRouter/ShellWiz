#!/usr/bin/python3 -I
"""The checks of screens.sh that look at pictures. They run inside the box.

screens.py bars TITLE...   the bar of every window against the bar of the first one
screens.py pages ID...     opens every settings page and looks for a title and content
screens.py panels          opens and closes the panels and compares the taskbar
screens.py sheet OUT FOLDER...  every page picture of the folders in one picture

A line that starts with WRONG says what is wrong.
"""
import glob
import os
import subprocess
import sys
import time

from PIL import Image, ImageChops, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
XT = os.path.join(HERE, "xt.py")


def run(*command):
    return subprocess.run(command, capture_output=True, text=True, timeout=60).stdout


def xt(*steps):
    run(XT, *map(str, steps))


def screen(name):
    """A picture of the screen, kept as NAME.png."""
    path = os.path.join(os.environ["T"], name + ".png")
    xt("shot", path)
    return Image.open(path).convert("RGB")


def ink(picture, color, more_than=60):
    """A mask of what stands out from a color."""
    difference = ImageChops.difference(picture, Image.new("RGB", picture.size, color))
    red, green, blue = difference.split()
    total = ImageChops.add(ImageChops.add(red, green), blue)
    return total.point(lambda value: 255 if value > more_than else 0)


def changed(one, other, ignore=()):
    """How many pixels differ, leaving out some areas (x, y, width, height)."""
    mask = ink(ImageChops.difference(one, other), (0, 0, 0), 12)
    for x, y, width, height in ignore:
        mask.paste(0, (x, y, x + width, y + height))
    return mask.histogram()[255]


def wait(seen, longest=20):
    """Until seen() says yes."""
    end = time.time() + longest
    while time.time() < end:
        if seen():
            return True
        time.sleep(0.2)
    return False


def window(title):
    """Where a window is seen: x, y, width, height."""
    found = dict(
        line.strip().split(":", 1)
        for line in run("xwininfo", "-name", title).splitlines()
        if ":" in line
    )
    if "Width" not in found:
        return None
    x = int(found["Absolute upper-left X"])
    y = int(found["Absolute upper-left Y"])
    width, height = int(found["Width"]), int(found["Height"])
    for name, sign in (("_NET_FRAME_EXTENTS", -1), ("_GTK_FRAME_EXTENTS", 1)):
        value = run("xprop", "-name", title, name).partition("=")[2]
        if value:
            left, right, top, bottom = (int(n) for n in value.split(","))
            x, y = x + sign * left, y + sign * top
            width -= sign * (left + right)
            height -= sign * (top + bottom)
    return x, y, width, height


def bar(picture, place):
    """The height, color and button places of a title bar."""
    x, y, width, _ = place
    column = x + 6
    color = picture.getpixel((column, y + 8))
    height = 8
    while height < 120:
        here = picture.getpixel((column, y + height))
        if sum(abs(a - b) for a, b in zip(here, color)) > 8:
            break
        height += 1
    left = x + width - 125
    mask = ink(picture.crop((left, y + 3, x + width - 3, y + height - 3)), color)
    used = [bool(mask.crop((at, 0, at + 1, mask.height)).getbbox()) for at in range(mask.width)]
    groups = []
    for at, is_used in enumerate(used):
        if not is_used:
            continue
        if groups and at - groups[-1][1] < 8:
            groups[-1][1] = at
        else:
            groups.append([at, at])
    buttons = []
    for first, last in groups:
        top, bottom = mask.crop((first, 0, last + 1, mask.height)).getbbox()[1::2]
        # The middle, from the right edge and from the top of the window.
        buttons.append(((first + last + 1) / 2 + left - x - width, (top + bottom) / 2 + 3))
    # Our line is the first pixel of a window. The one of other apps is around it.
    beside = [picture.getpixel((x + at, y + height // 2)) for at in (0, -1) if x + at >= 0]
    # Below the bar is the line of a window at rest.
    return height, color, buttons, beside, picture.getpixel((column, y + height))


def raised(title, ours, number):
    """A click on the bar brings the window to the front. Returns its bar."""
    x, y, width, _ = window(title)
    # Our settings lie over the middle of the others, so a window is clicked
    # beside them: left of them, or further right.
    if not ours:
        spot = x + 60
    elif x < ours:
        spot = x + min(60, (ours - x) // 2)
    else:
        spot = x + width - 150
    xt("click", spot, y + 20, "move", 10, 700, "still")
    return bar(screen(f"bar-{number}"), window(title))


def faults(ours, other):
    """What differs between two bars, by part."""
    height, color, buttons, (used, *_), rest = ours
    other_height, other_color, other_buttons, beside, _ = other
    wrong = {}
    if other_height != height:
        wrong["height"] = f"its bar is {other_height} high, ours is {height}"
    if max(abs(a - b) for a, b in zip(color, other_color)) > 3:
        wrong["color"] = f"its bar has the color {other_color}, ours has {color}"
    # The line fades from one to the other when another window comes into use.
    between = lambda seen: all(
        min(one, two) - 16 <= part <= max(one, two) + 16 for part, one, two in zip(seen, used, rest)
    )
    if not any(between(seen) for seen in beside):
        wrong["line"] = f"beside it are the colors {beside}, our line goes from {used} to {rest}"
    if len(other_buttons) != len(buttons):
        wrong["count"] = f"it shows {len(other_buttons)} buttons, ours has {len(buttons)}"
    elif any(
        abs(a - c) > 1.5 or abs(b - d) > 1.5
        for (a, b), (c, d) in zip(buttons, other_buttons)
    ):
        wrong["places"] = f"its buttons are at {other_buttons}, ours at {buttons}"
    return wrong


def bars(titles):
    """The first title is our window, and the others have to look like it."""
    seen, ours = {}, None
    for number, title in enumerate(titles, 1):
        if not wait(lambda: window(title)):
            print(f"WRONG: the window '{title}' did not open")
            continue
        xt("still")
        seen[title] = raised(title, ours, number)
        ours = ours or window(title)[0]
    first = titles[0]
    if first not in seen:
        return
    reference = seen.pop(first)
    print(f"ours: '{first}' is {reference[0]} high, color {reference[1]}, buttons {reference[2]}")
    if len(reference[2]) != 3:
        print(f"WRONG: '{first}' should show three buttons, {len(reference[2])} were seen")
    for title, other in seen.items():
        wrong = faults(reference, other)
        print(f"WRONG: '{title}': " + "; ".join(wrong.values()) if wrong else f"OK: '{title}' has our bar")


def pages(ids):
    program = os.environ["BIN"]
    look = os.environ.get("LOOK") or "dark"
    if not wait(lambda: window("Settings")):
        print("WRONG: the settings window did not open")
        return
    x, y, width, height = window("Settings")
    heading = (x + 228, y + 58, x + 700, y + 94)
    body = (x + 228, y + 96, x + width - 20, y + height - 56)
    last = screen("window").crop(heading)
    failed = []
    for page in ids:
        run(program, "--settings", page)

        def shown():
            return changed(screen("window").crop(heading), last) > 20

        arrived = wait(shown, 10)
        xt("still")
        picture = screen(f"page-{page}")
        last = picture.crop(heading)
        picture.crop((x, y, x + width, y + height)).save(os.path.join(os.environ["T"], f"page-{page}.png"))
        common = lambda area: max(picture.crop(area).getcolors(1 << 20))[1]
        wrong = []
        if not arrived:
            wrong.append("it did not open")
        if ink(picture.crop(heading), common(heading)).histogram()[255] < 40:
            wrong.append("no title is on the screen")
        if ink(picture.crop(body), common(body), 30).histogram()[255] < 500:
            wrong.append("the page is empty")
        if wrong:
            failed.append(page)
            print(f"WRONG: the page '{page}' in the {look} look: " + " and ".join(wrong))
    os.remove(os.path.join(os.environ["T"], "window.png"))
    print(f"{len(ids) - len(failed)} of {len(ids)} pages are right in the {look} look")
    if failed:
        print("WRONG: these pages failed: " + " ".join(failed))


# The clock and the meters on the desktop change by themselves.
WIDGETS = [(1190, 40, 240, 110), (1150, 550, 290, 262)]
CLOCK = (1306, 856, 76, 40)
PANELS = [
    ("Start", ["--toggle"]),
    ("quick settings", ["--do", "quick"]),
    ("calendar", ["--do", "calendar"]),
    ("notifications", ["--do", "notifications"]),
]


def settled():
    """A picture of the desktop once it has stopped changing."""
    last = screen("panel-before")

    def quiet():
        nonlocal last
        time.sleep(1.5)
        now = screen("panel-before")
        same = changed(now, last, [*WIDGETS, CLOCK]) == 0
        last = now
        return same

    if not wait(quiet, 30):
        print("WRONG: the desktop never stops changing")
    return last


def panels():
    program = os.environ["BIN"]
    xt("move", 700, 200, "still")
    before = settled()
    taskbar = (0, 852, before.width, before.height)
    above = (0, 0, before.width, 852)
    difference = lambda picture: changed(picture.crop(above), before.crop(above), WIDGETS)
    for number, (name, arguments) in enumerate(PANELS, 1):
        before = settled()
        run(program, *arguments)
        if not wait(lambda: difference(screen("now")) > 20000):
            print(f"WRONG: {name} did not open")
            continue
        xt("still")
        screen(f"panel-{number}")
        xt("key", "Escape")
        if not wait(lambda: difference(screen("now")) < 3000):
            print(f"WRONG: {name} did not close with Escape")
            continue
        xt("still")
        after = screen(f"panel-{number}-closed")

        def same():
            nonlocal after
            after = screen(f"panel-{number}-closed")
            return not changed(after.crop(taskbar), before.crop(taskbar), [(1306, 4, 76, 40)])

        if wait(same, 5):
            print(f"OK: {name} opens and closes, and the taskbar is as before")
        else:
            count = changed(after.crop(taskbar), before.crop(taskbar), [(1306, 4, 76, 40)])
            print(f"WRONG: the taskbar is not as before after {name}: {count} pixels differ")
    os.remove(os.path.join(os.environ["T"], "now.png"))


def sheet(out, folders):
    pictures = []
    for folder in folders:
        for path in sorted(glob.glob(os.path.join(folder, "page-*.png"))):
            look = os.path.basename(os.path.dirname(folder))
            pictures.append((f"{os.path.basename(path)[5:-4]} {look}", path))
    wide, high, columns = 250, 181, 8
    all_of_them = Image.new("RGB", (wide * columns, (high + 14) * -(-len(pictures) // columns)), "gray")
    draw = ImageDraw.Draw(all_of_them)
    for number, (name, path) in enumerate(pictures):
        x, y = number % columns * wide, number // columns * (high + 14)
        all_of_them.paste(Image.open(path).convert("RGB").resize((wide - 2, high)), (x, y + 14))
        draw.text((x + 2, y + 1), name, fill="black")
    all_of_them.save(out)


if __name__ == "__main__":
    what, rest = sys.argv[1], sys.argv[2:]
    if what == "bars":
        bars(rest)
    elif what == "pages":
        pages(rest)
    elif what == "panels":
        panels()
    else:
        sheet(rest[0], rest[1:])
    if what != "sheet":
        print(f"DONE {what}")
