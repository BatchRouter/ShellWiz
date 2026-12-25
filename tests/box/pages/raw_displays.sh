# A taskbar on every display, on X11. The box has one screen, so RandR cuts it
# into two displays, and takes one away again. Run it with SIZE=1920x1080.
window_manager
half=$((${SIZE%x*} / 2)) high=${SIZE#*x}
output=$(xrandr | awk '/ connected/{print $1; exit}')
xrandr --setmonitor '*Left' "$half/254x$high/238+0+0" "$output"
xrandr --setmonitor Right "$half/254x$high/238+$half+0" none
xrandr --listmonitors
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
desktop
# Windows of made-up apps: one on the first display, two on the second.
cat >"$T/two.py" <<'PY'
import ctypes as C, sys, time
X = C.CDLL("libX11.so.6")
X.XOpenDisplay.restype = C.c_void_p
X.XDefaultRootWindow.restype = X.XCreateSimpleWindow.restype = C.c_ulong
class Hint(C.Structure): _fields_ = [("name", C.c_char_p), ("kind", C.c_char_p)]
d = C.c_void_p(X.XOpenDisplay(None))
root = C.c_ulong(X.XDefaultRootWindow(d))
made = []
for name, x in ((b"Leftish", 150), (b"Rightish", int(sys.argv[1]) + 200), (b"Rightish", int(sys.argv[1]) + 300)):
    w = C.c_ulong(X.XCreateSimpleWindow(d, root, x, 150, 400, 250, 0, C.c_ulong(0), C.c_ulong(0x334455)))
    X.XSetClassHint(d, w, C.byref(Hint(name, name)))
    X.XStoreName(d, w, name)
    X.XMapWindow(d, w); X.XFlush(d); time.sleep(.5)
    X.XMoveWindow(d, w, x, 150); X.XFlush(d); made.append(w)
time.sleep(120)
PY
python3 -I "$T/two.py" $half &
sleep 2
bars() { pgrep -fc -- "--display-bar" || true; }
struts() {
    xwininfo -root -tree | awk '/"ShellWiz Taskbar"/{print $1}' | while read -r id; do
        xprop -id "$id" _NET_WM_STRUT_PARTIAL | sed 's/.*= //'
    done
}
say() { echo "$1: other bars $(bars)"; struts; }
picture() { "$XT" move 500 300 still 3 shot "$T/displays-$1.png"; }
say two; picture 1-every
echo '{"appearance": {"bar_own_windows": true}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
sleep 4; picture 2-own
# The panels of the second bar open on its display: previews, then Start.
"$XT" move 1540 1056 sleep .1 move 1540 1054 sleep 1.5 shot "$T/displays-3-previews.png"
"$XT" move 1400 500 sleep .8 click 1338 1056 sleep .5; picture 3-start
"$XT" click 1338 1056 sleep .5
xrandr --delmonitor Right
sleep 4; say unplugged; picture 4-unplugged
xrandr --setmonitor Right "$half/254x$high/238+$half+0" none
sleep 5; say plugged; picture 5-plugged
# The first display is less high: the room of its bar is measured from the
# lower edge of the other one, for as long as that is there.
xrandr --delmonitor Left
xrandr --setmonitor '*Left' "$half/254x$((high - 200))/238+0+0" "$output"
sleep 4; say lower
xrandr --delmonitor Right
sleep 4; say "lower alone"
grep -i panic "$T/shell.log"
# The two choices on the page of the taskbar.
"$BIN" --settings taskbar; sleep 2
"$XT" move 600 500 sleep .3
for turn in 1 2 3 4 5 6 7 8; do "$XT" wheel 4 sleep .6 shot "$T/displays-6-settings-$turn.png"; done
