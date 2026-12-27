# The taskbar on the right and then the left of two displays: one bar at that
# edge of each, and large windows leave both free. Run it with SIZE=1920x1080.
window_manager
half=$((${SIZE%x*} / 2)) high=${SIZE#*x}
output=$(xrandr | awk '/ connected/{print $1; exit}')
xrandr --setmonitor '*Left' "$half/254x$high/238+0+0" "$output"
xrandr --setmonitor Right "$half/254x$high/238+$half+0" none
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
# The same made-up windows as in displays.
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
bars() {
    for id in $(xwininfo -root -tree | awk '/"ShellWiz Taskbar"/{print $1}'); do
        xwininfo -id "$id" | awk '/Map State/{m=$NF} /Absolute upper-left X/{x=$NF} /Width:/{w=$NF} END{if (m == "IsViewable") printf "bar window from %s, %s wide; ", x, w}'
        xprop -id "$id" _NET_WM_STRUT_PARTIAL | sed -n 's/.*= /strut /p'
    done
}
large() {
    "$XT" move $1 400 sleep .5
    python3 -I "$T/bar_windows.py" Large:1 at=$1,200,300,200 max & large=$!
    "$XT" sleep 1.5
    local id
    id=$(xwininfo -name "Large document 1" | awk '/Window id/{print $4}')
    xwininfo -id "$id" | awk '/Absolute upper-left X/{x=$NF} /Width:/{w=$NF} END{print x, w}'
    "$XT" shot "$T/$PAGE-$edge-$2.png"
    kill $large; "$XT" sleep .5
}
for edge in Right Left; do
    echo "{\"appearance\": {\"bar_position\": \"$edge\"}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
    desktop; app=$!
    "$XT" sleep 3 still
    bars
    "$XT" shot "$T/$PAGE-$edge-1-bars.png"
    echo "$edge, maximized on the first display: $(large 100 2-first)"
    echo "$edge, maximized on the second: $(large $((half + 100)) 3-second)"
    kill $app $(pgrep -P $app); wait $app 2>/dev/null; sleep 1
done
grep -i panic "$T/shell.log"
