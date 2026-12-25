# The new options of the taskbar page, and "never" chosen there: the room of
# the bar is taken again.
window_manager
picture() { "$XT" still shot "$T/bar_settings-$1.png"; }
area() { echo "$1 work area: $(xprop -root _NET_WORKAREA | cut -d= -f2 | cut -d, -f1-4)"; }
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
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
echo '{"appearance": {"hide_bar": "Always"}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
desktop
"$XT" move 700 300 sleep 1; area always
"$BIN" --settings taskbar; "$XT" sleep 1.5
down 6; picture 1
# Never, on the card "Hide the taskbar".
"$XT" click 540 538 sleep 1.5 still; area never; picture 2
down 4; picture 3
grep -i panic "$T/shell.log"
