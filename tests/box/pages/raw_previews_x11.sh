# Live pictures of windows on an X11 desktop: over the taskbar, in the overview,
# for apps with our header, with one of their own, and minimized. It fails with
# WRONG. LIMIT=150
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
echo '{"appearance": {"animations": false, "peek": false}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
window_manager
cat >"$T/colors.py" <<'P'
"""A window that is red, or green, in turns of two seconds. argv: title bar|plain"""
import sys, time
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk
window = Gtk.Window(title=sys.argv[1])
window.set_default_size(500, 300)
if sys.argv[2] == "bar":
    window.set_titlebar(Gtk.HeaderBar(title=sys.argv[1], show_close_button=True))
area = Gtk.DrawingArea()
def draw(widget, on):
    on.set_source_rgb(*((1, 0, 0) if int(time.time()) % 4 < 2 else (0, 0.6, 0)))
    on.paint()
area.connect("draw", draw)
if sys.argv[1] == "Colors":
    GLib.timeout_add(100, lambda: area.queue_draw() or True)
window.add(area)
window.connect("destroy", Gtk.main_quit)
window.show_all()
# Above the place where the previews open.
window.move(800 if sys.argv[1] == "Colors" else 60, 60)
Gtk.main()
P
python3 -I "$T/colors.py" Colors plain 2>/dev/null &
python3 -I "$T/colors.py" Still bar 2>/dev/null &
python3 -I "$S/plain.py" Notes 200 120 560 360 2>/dev/null &
desktop
picture() { "$XT" still 3 shot "$T/$PAGE-$1.png"; }
# Red and green points in a part of a picture: file left top right bottom.
count() {
    python3 -I - "$@" <<'P'
import sys
from PIL import Image
part = Image.open(sys.argv[1]).convert("RGB").crop([int(n) for n in sys.argv[2:6]])
points = list(part.getdata())
red = sum(r > 200 and g < 60 and b < 60 for r, g, b in points)
green = sum(r < 60 and g > 120 and b < 60 for r, g, b in points)
print(red, green)
P
}
wide=${SIZE%x*} high=${SIZE#*x}
"$BIN" --do overview
sleep 1
xwininfo -name "Open windows" 2>/dev/null | grep -q IsViewable && echo "OK    the overview is open" || echo "WRONG the overview is missing"
# What lies under it is dimmed, so clear colors are only in the small pictures.
"$XT" shot "$T/$PAGE-1-overview.png" sleep 2 shot "$T/$PAGE-2-later.png"
now=$(count "$T/$PAGE-1-overview.png" 0 100 $wide $((high - 48)))
then=$(count "$T/$PAGE-2-later.png" 0 100 $wide $((high - 48)))
echo "red and green in the overview: $now, two seconds later: $then"
python3 -I - $now $then <<'P'
import sys
red, green, red_later, green_later = map(int, sys.argv[1:])
print("OK    the pictures are there and move" if max(red, green) > 5000 and
      abs(red - red_later) > 5000 and abs(green - green_later) > 5000
      else "WRONG the pictures are missing or stand still")
P
# What it costs while three small pictures are on the screen.
shell=$(grep -lx previews /proc/[0-9]*/task/*/comm 2>/dev/null | head -1 | cut -d/ -f3)
[ -n "$shell" ] || echo "WRONG nobody makes the pictures"
ticks() { cat /proc/"$1"/task/*/stat 2>/dev/null | awk -v name="$2" '$2 ~ name {n += $14 + $15} END {print n + 0}'; }
before=$(ticks "$shell" previews) all=$(ticks "$shell" .)
sleep 5
echo "in 5 s the pictures took $((($(ticks "$shell" previews) - before) * 10)) ms, the whole program $((($(ticks "$shell" .) - all) * 10)) ms"
"$XT" key Escape sleep 1
grep -lx previews /proc/[0-9]*/task/*/comm 2>/dev/null | grep -q . && echo "WRONG it goes on after the overview" || echo "OK    nothing runs without a picture on the screen"

# Over the taskbar.
"$XT" move $((wide / 2)) 300 sleep .5
for at in $(python3 -I - "$wide" <<'P'
import sys
print(*range(int(sys.argv[1]) // 2, int(sys.argv[1]) * 7 // 10, 24))
P
); do
    "$XT" move "$at" $((high - 30)) sleep .1 move "$at" $((high - 24)) sleep .8
    "$XT" shot "$T/$PAGE-try.png"
    set -- $(count "$T/$PAGE-try.png" 0 $((high - 300)) "$wide" $((high - 60)))
    if [ $(($1 + $2)) -gt 5000 ]; then cp "$T/$PAGE-try.png" "$T/$PAGE-3-taskbar.png"; break; fi
done
[ -e "$T/$PAGE-3-taskbar.png" ] && echo "OK    a preview over the taskbar at $at" || echo "WRONG no preview over the taskbar"
"$XT" move $((wide / 2)) 300 sleep 1
python3 -I - <<'P'
import subprocess
ids = subprocess.run(["xprop", "-root", "_NET_CLIENT_LIST"], capture_output=True, text=True).stdout.split("# ")[1].split(", ")
for window in ids:
    name = subprocess.run(["xprop", "-id", window.strip(), "WM_NAME"], capture_output=True, text=True).stdout
    if '"Still"' in name:
        print("minimized", window.strip())
        from ctypes import CDLL, c_void_p
        x = CDLL("libX11.so.6"); x.XOpenDisplay.restype = c_void_p
        d = c_void_p(x.XOpenDisplay(None)); x.XIconifyWindow(d, int(window, 16), 0); x.XFlush(d)
P
sleep 1
"$BIN" --do overview
"$XT" sleep 1; picture 4-minimized
"$XT" key Escape
grep -i "panic\|previews" "$T/shell.log"
echo DONE
