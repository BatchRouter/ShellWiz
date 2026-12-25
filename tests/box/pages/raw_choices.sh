# The small drawings beside the options of the taskbar and the desktop.
window_manager
picture() { "$XT" still shot "$T/choices-$1.png"; }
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
"$BIN" --settings taskbar; "$XT" sleep 1.5; picture 1-taskbar
down 12; picture 2-taskbar-below
"$BIN" --settings desktop; "$XT" sleep 1; down 25; picture 3-desktop-below
"$BIN" --settings clock; "$XT" sleep 1; picture 4-clock
grep -i panic "$T/shell.log"
