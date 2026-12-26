# The time from a press of the Super key until Start is first seen, and how much
# of it is ours. The rest belongs to the window managers of the box, which draw
# with the processor. LIMIT=100. Says something only about a finished build.
export SHELLWIZ_FRAMES=60
# Without options the welcome guide opens and is drawn along with every picture.
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
echo '{}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
window_manager
desktop
measure() {
    python3 -I - "$1" <<'PY'
import ctypes as C, sys, time, statistics
X = C.CDLL('libX11.so.6'); T = C.CDLL('libXtst.so.6')
X.XOpenDisplay.restype = C.c_void_p; X.XDefaultRootWindow.restype = C.c_ulong
X.XStringToKeysym.restype = C.c_ulong; X.XKeysymToKeycode.restype = C.c_ubyte
d = C.c_void_p(X.XOpenDisplay(None)); root = C.c_ulong(X.XDefaultRootWindow(d))
X.XKeysymToKeycode.argtypes = [C.c_void_p, C.c_ulong]
class I(C.Structure): _fields_ = [('w', C.c_int), ('h', C.c_int), ('xo', C.c_int), ('fmt', C.c_int), ('data', C.c_void_p), ('bo', C.c_int), ('bu', C.c_int), ('bbo', C.c_int), ('pad', C.c_int), ('depth', C.c_int), ('bpl', C.c_int), ('bpp', C.c_int)]
X.XGetImage.restype = C.POINTER(I)
X.XGetImage.argtypes = [C.c_void_p, C.c_ulong, C.c_int, C.c_int, C.c_uint, C.c_uint, C.c_ulong, C.c_int]
X.XDestroyImage.argtypes = [C.c_void_p]
def grab():
    p = X.XGetImage(d, root, 620, 420, 160, 60, 0xffffffff, 2); im = p.contents
    raw = C.string_at(im.data, im.bpl * im.h); X.XDestroyImage(p); return raw
key = X.XKeysymToKeycode(d, X.XStringToKeysym(b'Super_L'))
def press(down):
    T.XTestFakeKeyEvent(d, key, down, 0); X.XFlush(d)
times = []
for _ in range(7):
    time.sleep(1.2)
    before = grab()
    start = time.monotonic()
    press(1); press(0)
    while grab() == before and time.monotonic() - start < 2:
        time.sleep(.001)
    times.append((time.monotonic() - start) * 1000)
    time.sleep(.6)
    press(1); press(0)
print(sys.argv[1] + ', ms from the Super key to the first changed picture:', [round(t) for t in times])
print('first opening', round(times[0]), 'median of the rest', round(statistics.median(times[1:])))
PY
}
measure 'with animations'
gsettings set org.cinnamon.desktop.interface enable-animations false
"$XT" sleep 1 still
measure 'without animations'
python3 -I - "${XDG_STATE_HOME:-$HOME/.local/state}/ShellWiz/ShellWiz.log" <<'PY'
import re, statistics, sys
ours = [int(ms) for ms in re.findall(r'a panel was drawn (\d+) ms after its key', open(sys.argv[1]).read())]
print('our part, ms:', ours)
middle = statistics.median(ours)
print('OK   ' if len(ours) == 14 and middle <= 50 else 'WRONG', 'Start is drawn within 50 ms of the key:', middle)
PY
grep -i panic "$T/shell.log"
