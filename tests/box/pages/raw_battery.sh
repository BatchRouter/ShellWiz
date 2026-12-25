# The text beside the battery in the bar. Two made-up batteries count as one.
window_manager
export PATH=$T/bin:$PATH
: >"$CALLS"
PAGE=quick python3 -I "$T/mock_base.py" "$CALLS" >"$T/quick.mock" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
bar() { "$XT" move 700 300 sleep 1 still shot "$T/battery-$1.png"; }
chosen() { echo "{\"appearance\": {\"battery_text\": \"$1\"}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; "$XT" sleep 2; }
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
desktop
bar 1-none
chosen Percent; bar 2-percent
chosen TimeLeft; bar 3-time
"$BIN" --settings taskbar; "$XT" sleep 1.5
python3 - <<'PY'
import ctypes as C, time
X, T = C.CDLL('libX11.so.6'), C.CDLL('libXtst.so.6')
X.XOpenDisplay.restype = C.c_void_p
d = C.c_void_p(X.XOpenDisplay(None))
T.XTestFakeMotionEvent(d, -1, 1000, 400, 0)
for _ in range(16):
    for pressed in (1, 0): T.XTestFakeButtonEvent(d, 5, pressed, 0)
    X.XFlush(d); time.sleep(.05)
PY
bar 4-settings
grep -i panic "$T/shell.log"
