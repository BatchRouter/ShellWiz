#!/usr/bin/python3 -I
"""Reads the accessibility tree of the running program, as a screen reader does.

  access.py tree      one line for each control: window, role, name, states, value, place
  access.py focus     the control that has the keyboard
  access.py check DIR what is missing in the trees written to DIR/*.tree
  access.py walk DIR NAME [MOST]
                      goes through a place with Tab and back with Shift+Tab. Writes
                      DIR/NAME.walk: each control that had the keyboard, and whether
                      something changed around it on the screen

Only inside the test box: it refuses to talk to any other bus.
"""
import os
import re
import shutil
import subprocess
import sys

COLUMNS = ("window", "role", "name", "states", "value", "place")
STATES = ("focused", "checked", "expanded", "disabled", "selected", "checkable")
# What can be pressed, set or typed into.
PRESSED = {"push button", "button", "toggle button", "check box", "radio button", "switch",
           "slider", "combo box", "menu item", "check menu item", "radio menu item", "link",
           "page tab", "list item", "entry", "text", "password text", "spin button", "tree item",
           # Something that takes the keyboard and does not say what it is.
           "unknown"}
# What has to say whether it is on. A toggle button that is off has no state,
# its role says that it has one.
CHOICES = {"check box", "radio button", "switch", "check menu item", "radio menu item"}


DAY = re.compile(r"(Mon|Tue|Wed|Thu|Fri|Sat|Sun), \d")


def box_only():
    bus = os.environ.get("DBUS_SESSION_BUS_ADDRESS", "")
    if os.environ.get("T") != "/tmp/box" or not bus.startswith("unix:path=/tmp/"):
        sys.exit("access.py works only inside the test box")


def states(node, pyatspi):
    found = node.getState()
    names = {"focused": pyatspi.STATE_FOCUSED, "checked": pyatspi.STATE_CHECKED,
             "expanded": pyatspi.STATE_EXPANDED, "selected": pyatspi.STATE_SELECTED,
             "checkable": pyatspi.STATE_CHECKABLE}
    on = [name for name, state in names.items() if found.contains(state)]
    if node.getRoleName() == "toggle button" and found.contains(pyatspi.STATE_PRESSED):
        on.append("checked")
    if not found.contains(pyatspi.STATE_SENSITIVE) and not found.contains(pyatspi.STATE_ENABLED):
        on.append("disabled")
    return ",".join(on)


def value(node):
    try:
        number = node.queryValue()
        return f"{number.currentValue:g}"
    except NotImplementedError:
        pass
    try:
        text = node.queryText()
        return text.getText(0, -1)[:60]
    except NotImplementedError:
        return ""


def place(node, pyatspi):
    try:
        at = node.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
    except NotImplementedError:
        return ""
    return f"{at.x},{at.y},{at.width},{at.height}"


def walk(node, window, pyatspi, out):
    for child in node:
        if child is None:
            continue
        try:
            row = (window, child.getRoleName(), child.name or "", states(child, pyatspi),
                   value(child), place(child, pyatspi))
            out.append(row)
            walk(child, window, pyatspi, out)
        except Exception as error:  # A control can go away while it is read.
            if "disappeared" not in str(error) and "UnknownObject" not in str(error):
                print(f"# {window}: {error}", file=sys.stderr)


def rows():
    box_only()
    import pyatspi
    out = []
    for app in pyatspi.Registry.getDesktop(0):
        # Other programs of the box, such as a GTK app, are not ours to check.
        if app is None or app.name != "shellwiz":
            continue
        for frame in app:
            if frame is None:
                continue
            window = frame.name or app.name or "?"
            out.append((window, frame.getRoleName(), frame.name or "", states(frame, pyatspi), "",
                        place(frame, pyatspi)))
            walk(frame, window, pyatspi, out)
    return out


def line(row):
    return "\t".join(str(part).replace("\t", " ").replace("\n", " / ") for part in row)


def box_of(row):
    parts = row["place"].split(",")
    return tuple(map(int, parts)) if len(parts) == 4 else None


def beside(one, other):
    """Whether two controls touch or nearly do."""
    a, b = box_of(one), box_of(other)
    if not a or not b:
        return False
    across = max(a[0], b[0]) - min(a[0] + a[2], b[0] + b[2])
    down = max(a[1], b[1]) - min(a[1] + a[3], b[1] + b[3])
    return across <= 12 and down <= 12


def problems(table):
    """What a screen reader could not say well about the controls of one tree."""
    found = []
    found += [f'window without a name at {row["place"]}' for row in table
              if row["role"] == "frame" and not row["name"].strip()]
    pressed = [row for row in table if row["role"] in PRESSED]
    for row in pressed:
        name = row["name"].strip()
        what = f'{row["window"]}: {row["role"]} "{name}"'
        if not name and row["role"] not in ("entry", "text", "password text"):
            found.append(f'no name: {what} at {row["place"]}')
        elif not name and not row["value"].strip():
            found.append(f'no name: {what} at {row["place"]}')
        elif name and not any(sign.isalnum() for sign in name) and len(name) > 0:
            found.append(f"only a symbol: {what}")
        elif re.search(r"\.(png|jpe?g|svg|webp|ico)$", name, re.I):
            found.append(f"a file name: {what}")
        if row["role"] in CHOICES and "checkable" not in row["states"] \
                and "checked" not in row["states"]:
            found.append(f"no state: {what}")
    for at, one in enumerate(pressed):
        for other in pressed[at + 1:]:
            # The same place is one control listed twice.
            if one["name"] and one["name"] == other["name"] and one["role"] == other["role"] \
                    and one["window"] == other["window"] and one["place"] != other["place"] \
                    and beside(one, other):
                found.append(f'same name: {one["window"]}: {one["role"]} "{one["name"]}" twice')
    return found


def check(folder):
    seen = {}
    for file in sorted(os.listdir(folder)):
        if not file.endswith(".tree"):
            continue
        with open(os.path.join(folder, file), encoding="utf-8") as source:
            table = [dict(zip(COLUMNS, text.rstrip("\n").split("\t"))) for text in source
                     if text.count("\t") == len(COLUMNS) - 1]
        for problem in problems(table):
            # One control seen in several trees counts once.
            seen.setdefault(problem, file[:-5])
    for problem, first in seen.items():
        print(f"{problem}   [{first}]")
    print(f"TO FIX: {len(seen)}")


def focused(table):
    held = [row for row in table if "focused" in row[3].split(",") and row[1] != "frame"]
    return held[-1] if held else None


def press(key):
    xt = os.environ["XT"]
    subprocess.run([xt, "key", key, "still", "2"], check=True)


def picture(file):
    subprocess.run([os.environ["XT"], "shot", file], check=True)


def seen(before, after, at):
    """Whether something changed on or right around the control."""
    from PIL import Image, ImageChops
    x, y, width, height = (int(part) for part in at.split(","))
    # The place of a text field is that of its text, and its edge is around it.
    area = (max(x - 10, 0), max(y - 10, 0), x + width + 10, y + height + 10)
    one = Image.open(before).convert("RGB").crop(area)
    other = Image.open(after).convert("RGB").crop(area)
    return ImageChops.difference(one, other).getbbox() is not None


def walk_keys(folder, name, most=90):
    before, after = (os.path.join(folder, f"walk-{part}.png") for part in ("before", "after"))
    path, unseen, keys = [], [], []
    picture(before)
    for _ in range(most):
        press("Tab")
        picture(after)
        row = focused(rows())
        key = row and (row[0], row[1], row[2], row[5])
        if key and keys[-2:] == [key, key]:
            print(f"NOT OK: {name}: Tab does not leave {row[2]}")
            return
        # The first two controls again mean that Tab has been around. One is
        # not enough: a page can have several "More options" in one spot.
        names = [key and key[:3] for key in keys + [key]]
        if len(names) > 3 and names[-2:] == names[:2]:
            del keys[-1], path[-1]
            press("Shift_L+Tab")
            break
        keys.append(key)
        if row:
            visible = seen(before, after, row[5])
            path.append(line(row) + ("" if visible else "\tNOT SEEN"))
            if not visible:
                unseen.append(row[2])
        else:
            path.append("nothing")
            if path[-5:] == ["nothing"] * 5:
                print(f"NOT OK: {name}: no control has the keyboard after {len(path)} times Tab")
                return
        shutil.copy(after, before)
    else:
        print(f"NOT OK: {name}: Tab was not around after {most} times")
    table = rows()
    window = next((key[0] for key in keys if key), None)
    reached = {(key[1], key[2]) for key in keys if key}
    skipped = sorted({f"{row[1]} \"{row[2]}\"" for row in table
                      if row[0] == window and row[1] in PRESSED - {"unknown"}
                      and "disabled" not in row[3] and (row[1], row[2]) not in reached
                      # The days of a month are one stop, and arrows move in them.
                      and not DAY.match(row[2])})
    # One step on was the first control again, so the way back starts there.
    back = []
    for _ in range(min(len(keys), 8)):
        press("Shift_L+Tab")
        row = focused(rows())
        back.append(row and (row[0], row[1], row[2]))
    # A page that scrolls has its controls elsewhere on the way back.
    wanted = [key and key[:3] for key in reversed(keys)][:len(back)]
    with open(os.path.join(folder, name + ".walk"), "w", encoding="utf-8") as out:
        print("\n".join(path), file=out)
    print(f"{name}: {len(keys)} stops, not seen {len(unseen)} {unseen[:6]}, "
          f"never reached {len(skipped)} {skipped[:6]}, "
          f"back the same way: {'yes' if back == wanted else 'no'}")


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else "tree"
    if what == "check":
        check(sys.argv[2])
    elif what == "walk":
        box_only()
        walk_keys(sys.argv[2], sys.argv[3], *map(int, sys.argv[4:]))
    elif what == "focus":
        row = focused(rows())
        print(line(row) if row else "nothing")
    else:
        for row in rows():
            print(line(row))
