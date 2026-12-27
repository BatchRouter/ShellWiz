# The two choices on the Taskbar page: their pictures, and the page further on.
window_manager
picture() { "$XT" still 3 shot "$T/$PAGE-$1.png"; }
desktop
# down N: turns the wheel over the page.
down() { python3 - "$1" <<'PY'
import ctypes as C, sys, time
X, T = C.CDLL('libX11.so.6'), C.CDLL('libXtst.so.6')
X.XOpenDisplay.restype = C.c_void_p
d = C.c_void_p(X.XOpenDisplay(None))
T.XTestFakeMotionEvent(d, -1, 1190, 400, 0)
for _ in range(int(sys.argv[1])):
    for pressed in (1, 0): T.XTestFakeButtonEvent(d, 5, pressed, 0)
    X.XFlush(d); time.sleep(.05)
PY
}
"$BIN" --settings taskbar; "$XT" sleep 2; picture 1-top
down 5; picture 2-further
down 4; picture 3-further
grep -i panic "$T/shell.log"
