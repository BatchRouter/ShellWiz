# Icons and a widget on two displays, on X11: one is dragged over, a display
# goes, comes back and gets smaller. The box has one screen, so RandR cuts it in
# two. Run it with SIZE=1920x1080.
window_manager
half=$((${SIZE%x*} / 2)) high=${SIZE#*x}
output=$(xrandr | awk '/ connected/{print $1; exit}')
right() { xrandr --setmonitor Right "$1/254x$2/238+$half+0" none; }
xrandr --setmonitor '*Left' "$half/254x$high/238+0+0" "$output"
right "$half" "$high"
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME/ShellWiz"
for name in a b c; do echo "$name" >"$HOME/Desktop/$name.txt"; done
cat >"$XDG_CONFIG_HOME/ShellWiz/widgets.json" <<'JSON'
{"displays": {"Right": [{"kind": "notes", "on": true, "size": "medium",
  "place": {"right": false, "bottom": false, "x": 600, "y": 300}}]}}
JSON
desktop
picture() { "$XT" move 500 700 still 4 shot "$T/desk-$1.png"; }
# check STEP: the places of the two dragged icons and of the widget are the ones
# that were saved by the drags.
check() {
    python3 -I - "$1" "$XDG_CONFIG_HOME/ShellWiz" <<'PY'
import json, sys
step, folder = sys.argv[1:]
icons = json.load(open(folder + "/desktop-icons.json"))
widget = json.load(open(folder + "/widgets.json"))["displays"].get("Right", [{}])
found = [icons.get("a.txt"), icons.get("b.txt"), widget[0].get("place")]
wanted = [{"display": "Right", "cell": [2, 2]}, {"display": "Right", "cell": [7, 7]},
          {"right": False, "bottom": False, "x": 600.0, "y": 300.0}]
if step == "start":
    wanted = wanted[2:]
    found = found[2:]
    ok = found == wanted and all(v["display"] == "Left" for v in icons.values())
else:
    ok = found == wanted
print("OK" if ok else "WRONG", step, found if ok else (found, icons))
PY
}
picture 1-start; check start
# The files lie below Home and Trash.
drag() { "$XT" move "$1" "$2" sleep .3 press sleep .3 move $(($1 + 40)) "$2" sleep .3 move "$3" "$4" sleep .8 release sleep 1.5; }
drag 65 272 1237 272
drag 65 376 1767 792
picture 2-dragged; check dragged
xrandr --delmonitor Right
sleep 4; picture 3-unplugged; check unplugged
right "$half" "$high"
sleep 4; picture 4-plugged; check plugged
xrandr --delmonitor Right
right 560 600
sleep 4; picture 5-smaller; check smaller
xrandr --delmonitor Right
right "$half" "$high"
sleep 4; picture 6-large-again; check "large again"
grep -i panic "$T/shell.log"
cat "$XDG_CONFIG_HOME/ShellWiz/desktop-icons.json"; echo
