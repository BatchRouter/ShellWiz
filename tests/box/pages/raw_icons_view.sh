# Icon size, order and stacks, picked on the desktop itself and in Settings.
window_manager
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME"
python3 - "$HOME/Desktop" <<'P'
import os, pathlib, sys, zipfile
from PIL import Image
desk = pathlib.Path(sys.argv[1])
(desk / "Projects").mkdir()
for number, (name, size) in enumerate([("notes.txt", 900), ("todo.txt", 20), ("list.md", 400)]):
    (desk / name).write_text("a" * size)
for name, color in [("beach.png", "orange"), ("hill.png", "green")]:
    Image.new("RGB", (60, 40), color).save(desk / name)
with zipfile.ZipFile(desk / "old.zip", "w") as out:
    out.writestr("a", "a" * 5000)
for age, name in enumerate(sorted(os.listdir(desk))):
    os.utime(desk / name, (1_700_000_000 - age * 1000,) * 2)
P
picture() { "$XT" still shot "$T/view-$1.png"; }
saved() { echo "$1: $(python3 -I -c 'import json,sys; a=json.load(open(sys.argv[1]))["appearance"]; print(a["icon_size"], a["icon_sort"], a["icon_stacks"])' "$XDG_CONFIG_HOME/ShellWiz/desktop.json" 2>&1)"; }
desktop
picture 0-start
"$XT" rclick ${MENU:-700 250} sleep 1; picture 1-menu
"$XT" move 740 568 sleep 1.2; picture 2-view
"$XT" click 1152 632 sleep 1.2; picture 3-large; saved large
"$XT" rclick 700 250 sleep 1 move 740 608 sleep 1.2; picture 4-sort
"$XT" click 608 672 sleep 2.5; picture 5-by-size; saved size
"$XT" rclick 700 250 sleep 1 move 740 528 sleep 1.2; picture 6-view-again
"$XT" click 1008 712 sleep 2; picture 7-stacks; saved stacks
"$XT" click 76 455 sleep 1.5; picture 8-open-stack
"$XT" click 76 455 sleep 1.5; picture 9-closed
"$BIN" --settings desktop; "$XT" sleep 3 still; picture 10-settings
"$XT" move 700 500 wheel 9 sleep 1.5; picture 11-settings-icons
grep -i panic "$T/shell.log"
