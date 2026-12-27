# Dragging a pinned app: start, middle, let go, after a restart, and given up.
# Then the middle button and the wheel on an app with two windows.
window_manager
picture() { "$XT" still shot "$T/drag-$1.png"; }
desktop
app=$!
# The first pinned app and two places to the right of it.
x=714 y=875 to=$((714 + 84))
"$XT" move 1100 200; picture 1
"$XT" move $x $y sleep .3 press sleep .2 move $((x + 20)) $y sleep .4; picture 2
"$XT" move $((x + 50)) $y sleep .4; picture 3
"$XT" move $to $y sleep .4; picture 4
"$XT" release sleep .5 move 1100 200; picture 5
kill $app; wait $app 2>/dev/null
desktop
app=$!
"$XT" move 1100 200; picture 6-after-restart
# Far above the bar, and Escape: both change nothing.
"$XT" move $x $y sleep .3 press sleep .2 move $to $y sleep .3 move $to 700 sleep .4; picture 7-far
"$XT" release sleep .5 move 1100 200; picture 8
"$XT" move $x $y sleep .3 press sleep .2 move $to $y sleep .3 key Escape sleep .4; picture 9-escape
"$XT" release sleep .5 move 1100 200; picture 10
# Two windows of one made-up app.
cat >"$T/twins.py" <<'PY'
import ctypes as C, time
X = C.CDLL('libX11.so.6')
X.XOpenDisplay.restype = C.c_void_p
X.XDefaultRootWindow.restype = X.XCreateSimpleWindow.restype = C.c_ulong
class Hint(C.Structure): _fields_ = [('name', C.c_char_p), ('kind', C.c_char_p)]
d = C.c_void_p(X.XOpenDisplay(None)); root = C.c_ulong(X.XDefaultRootWindow(d))
for n in (1, 2):
    w = C.c_ulong(X.XCreateSimpleWindow(d, root, 200 * n, 100 * n, 300, 200, 0, C.c_ulong(0), C.c_ulong(0x334455)))
    X.XSetClassHint(d, w, C.byref(Hint(b'twin', b'Twin')))
    X.XStoreName(d, w, b'Twin %d' % n)
    X.XMapWindow(d, w); X.XFlush(d); time.sleep(.5)
time.sleep(120)
PY
# 2 is the middle button, 4 and 5 are the wheel.
cat >"$T/button.py" <<'PY'
import ctypes as C, sys, time
X = C.CDLL('libX11.so.6'); XT = C.CDLL('libXtst.so.6')
X.XOpenDisplay.restype = C.c_void_p
d = C.c_void_p(X.XOpenDisplay(None))
button = int(sys.argv[1])
for down in (1, 0):
    XT.XTestFakeButtonEvent(d, button, down, 0)
    # A made-up wheel click counts both ways, so both have to come together.
    if button < 4:
        X.XFlush(d); time.sleep(.08)
X.XFlush(d); time.sleep(.8)
PY
button() { python3 -I "$T/button.py" "$1"; }
front() {
    local id=$(xprop -root _NET_ACTIVE_WINDOW | grep -o '0x[0-9a-f]*')
    echo "$1: in front: $(xprop -id "$id" WM_NAME 2>/dev/null | cut -d= -f2), windows: $(xprop -root _NET_CLIENT_LIST | grep -o '0x[0-9a-f]*' | wc -l)"
}
python3 -I "$T/twins.py" & "$XT" sleep 2 still
# The twins are the last app; files are the first pin after the drag above.
twin=945 files=693
"$XT" move $twin $y still; front start
button 5; front "wheel down"
button 5; front "wheel down again"
button 4; front "wheel up"
picture 11-wheel
"$XT" move $files $y still; button 5; front "wheel on an app without windows"
button 2; "$XT" sleep 2 still; front "middle click opens"; picture 12-middle
# The same button closes once the option says so.
kill $app; wait $app 2>/dev/null
cp "$T/shell.log" "$T/shell-first.log"
saved=$(grep -rl '"middle_click"' "$XDG_CONFIG_HOME" | head -1)
sed -i 's/"middle_click": *"Open"/"middle_click": "Close"/' "$saved"
desktop
"$XT" sleep 1 still; picture 13
"$XT" move 966 $y still; front before; button 2; front "middle click closes"
grep -i panic "$T/shell.log"
