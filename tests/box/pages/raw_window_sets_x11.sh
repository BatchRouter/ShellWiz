# The same sets and rules on a desktop with a window manager of its own.
window_manager
source "$T/raw_start_common.sh"
picture() { "$XT" still 1.5 shot "$T/setsx-$1.png"; }
mkdir -p "$XDG_DATA_HOME/applications"
cat >"$T/window.py" <<'PY'
import sys, gi
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk
name, x, y, width, height = sys.argv[1], *map(int, sys.argv[2:])
GLib.set_prgname(name)
window = Gtk.Window(title=name, default_width=width, default_height=height)
window.connect("destroy", Gtk.main_quit)
window.show_all()
if x >= 0:
    window.move(x, y)
Gtk.main()
PY
for name in Notes Paper; do
    printf '[Desktop Entry]\nType=Application\nName=%s\nIcon=text-editor\nStartupWMClass=%s\nExec=env GDK_BACKEND=x11 python3 -I %s %s -1 -1 400 300\n' \
        $name $name "$T/window.py" $name >"$XDG_DATA_HOME/applications/$name.desktop"
done
window() { env GDK_BACKEND=x11 python3 -I "$T/window.py" "$@" 2>>"$T/gtk.log" & }
sets=$XDG_CONFIG_HOME/ShellWiz/window-sets.json
areas() { python3 -I -c '
import json, sys
for one in json.load(open(sys.argv[1]))["sets"]:
    print(one["name"], *(f"""{w["name"]} {w["manner"]["area"]} {w["manner"]["part"]}""" for w in one["windows"]), sep=" | ")
' "$sets"; }
desktop
app=$!
window Notes 100 120 500 300; notes=$!; sleep 1; window Paper 800 200 450 350; paper=$!; sleep 1.5
"$BIN" --do save-windows; sleep 1; areas; picture 1-before
kill $notes $paper; sleep .5
window Notes 600 500 300 200; sleep 1.5; picture 2-moved
open; "$XT" type "notes and" sleep 1 key Return sleep 3; picture 3-back
"$BIN" --do save-windows; sleep 1; areas
# A rule, from the taskbar.
python3 -I - "$sets" <<'PY'
import json, sys
saved = json.load(open(sys.argv[1]))
window = saved["sets"][0]["windows"][0]
saved["rules"] = [{"app": window["app"], "name": window["name"], "manner": window["manner"]}]
saved["sets"] = []
json.dump(saved, open(sys.argv[1], "w"))
PY
kill $app; wait $app 2>/dev/null; pkill -f window.py; sleep .5
desktop
window Notes 700 400 300 200; sleep 2; "$BIN" --do save-windows; sleep 1; areas; picture 4-rule
grep -i "panic\|place" "$T/shell.log"
