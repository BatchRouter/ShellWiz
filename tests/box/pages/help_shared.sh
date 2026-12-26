# What the two cases for the pictures of the help share. Everything on them is
# made up: apps, files, the person, the network and the log.

# The account's own name is on Start, so the program sees a made-up one.
awk -F: -v OFS=: -v me="$(id -u)" '$3 == me {$1 = "alex"; $5 = "Alex Example"} {print}' /etc/passwd >"$T/passwd"
printf '#!/bin/sh\nexec bwrap --dev-bind / / --ro-bind "%s" /etc/passwd --die-with-parent "%s" "$@"\n' \
    "$T/passwd" "$BIN" >"$T/shellwiz"
chmod +x "$T/shellwiz"
BIN=$T/shellwiz

export XDG_DATA_DIRS=$T/data GSETTINGS_SCHEMA_DIR=/usr/share/glib-2.0/schemas
mkdir -p "$XDG_DATA_HOME/applications" "$XDG_CONFIG_HOME/ShellWiz" "$T/help" "$T/icons" \
    "$HOME/Desktop" "$HOME/Documents/Trips" "$HOME/Documents/Recipes" "$HOME/pictures" \
    "$HOME/Music" "$HOME/Downloads"
config=$XDG_CONFIG_HOME/ShellWiz
pins=$(python3 -I - "$XDG_DATA_HOME/applications" "$T/icons" <<'PY'
import json, sys
from PIL import Image, ImageDraw
apps, icons = sys.argv[1:]
made = [("Atlas", (58, 110, 220)), ("Brush", (214, 90, 70)), ("Chart", (40, 150, 110)),
        ("Dial", (150, 90, 190)), ("Easel", (220, 160, 40)), ("Calculator", (80, 90, 110))]
pins = []
for name, color in made:
    icon = Image.new("RGBA", (128, 128))
    draw = ImageDraw.Draw(icon)
    draw.rounded_rectangle((6, 6, 122, 122), 28, fill=color)
    at = made.index((name, color))
    if at % 3 == 0: draw.ellipse((34, 34, 94, 94), fill="white")
    elif at % 3 == 1: draw.polygon([(64, 28), (100, 96), (28, 96)], fill="white")
    else:
        for bar, high in enumerate((34, 58, 46)):
            draw.rectangle((32 + bar * 24, 96 - high, 48 + bar * 24, 96), fill="white")
    icon.save(f"{icons}/{name}.png")
    path = f"{apps}/{name.lower()}.desktop"
    open(path, "w").write(f"[Desktop Entry]\nType=Application\nName={name}\nExec=true\nIcon={icons}/{name}.png\n")
    pins.append({"label": name, "path": path, "kind": "App"})
print(json.dumps(pins[:5]))
PY
)
printf 'Pack the tent, the map and two cups.\n' >"$HOME/Documents/Packing list.txt"
printf 'Flour, water, salt and time.\n' >"$HOME/Documents/Recipes/Bread.txt"
echo "Dear Sam" >"$HOME/Desktop/Letter.txt"
echo "1. Water the plants" >"$HOME/Desktop/Plan.txt"
source "$T/widgets_made_up.sh"
made_up_pictures "$HOME/pictures"

# One of our own pictures, not the one of the system this runs on.
echo '{"mode":"ours","ours":"silk"}' >"$config/wallpaper.json"

# saved LOOK_OPTIONS: the pins, and options of the taskbar such as the colors.
saved() { echo "{\"appearance\":{$1},\"pins\":$pins}" >"$config/desktop.json"; }

# keep NAME WIDTH [X Y W H]: the screen, or a part of it, as a picture of the help.
keep() {
    local name=$1 width=$2
    shift 2
    "$XT" still 2 shot "$T/whole.png"
    python3 -I - "$T/whole.png" "$T/help/$name.png" "$width" "$@" <<'PY'
import sys
from PIL import Image
source, target, width, *box = sys.argv[1:]
picture = Image.open(source).convert("RGB")
if box:
    x, y, w, h = map(int, box)
    picture = picture.crop((max(x, 0), max(y, 0), min(x + w, picture.width), min(y + h, picture.height)))
width = min(int(width), picture.width)
picture = picture.resize((width, round(picture.height * width / picture.width)), Image.LANCZOS)
# Fewer colors keep the file small without a change that can be seen at this size.
picture.quantize(192, method=Image.MEDIANCUT, dither=Image.NONE).save(target, optimize=True)
PY
}
# window NAME: where a window is, as "x y width height" with its header.
window() {
    xwininfo -name "$1" 2>/dev/null | awk '/Absolute upper-left X/{x=$NF} /Absolute upper-left Y/{y=$NF} /Width/{w=$NF} /Height/{h=$NF} END{print x, y, w, h}'
}
