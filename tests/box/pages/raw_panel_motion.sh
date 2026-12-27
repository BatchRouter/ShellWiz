# Films: panels that grow out of their buttons, change and leave, and previews
# that glide from one app to the next. Then the same without animations.
window_manager
desktop
tools=$(dirname "$XT")
film() { "$tools/film.py" "$T/panel_motion-$1.png" "${@:2}" & filming=$!; sleep .3; }
picture() { "$XT" move 700 200 still shot "$T/panel_motion-$1.png"; }
# What can be seen of the taskbar window and where it takes clicks. After a
# movement, both have to be the same again.
shapes() {
    python3 -I - <<'PY'
import ctypes as C, subprocess, re
x = C.CDLL('libX11.so.6'); e = C.CDLL('libXext.so.6')
x.XOpenDisplay.restype = C.c_void_p
d = C.c_void_p(x.XOpenDisplay(None))
class R(C.Structure): _fields_ = [('x', C.c_short), ('y', C.c_short), ('w', C.c_ushort), ('h', C.c_ushort)]
e.XShapeGetRectangles.restype = C.POINTER(R)
tree = subprocess.run(['xwininfo', '-root', '-tree'], capture_output=True, text=True).stdout
for line in tree.splitlines():
    found = re.match(r'\s*(0x\w+) .*shellwiz.*\s(\d+)x(\d+)\+', line, re.I)
    if not found or int(found[3]) >= 900 or int(found[2]) < 1000:
        continue
    for kind, name in ((0, 'seen'), (2, 'clicks')):
        n, order = C.c_int(), C.c_int()
        r = e.XShapeGetRectangles(d, C.c_ulong(int(found[1], 16)), kind, C.byref(n), C.byref(order))
        print(name, sorted((r[i].x, r[i].y, r[i].w, r[i].h) for i in range(n.value)))
PY
}

tray="990 260 450 640"
film network 1.0 $tray; "$XT" click 1228 875; wait $filming; picture 1-network
shapes
film to-sound 1.0 $tray; "$XT" click 1258 875; wait $filming; picture 2-sound
film to-calendar 1.0 $tray; "$XT" click 1384 875; wait $filming; picture 3-calendar
film close 1.0 $tray; "$XT" key Escape; wait $filming; picture 4-closed
shapes
film notices 1.0 $tray; "$XT" click 1406 875; wait $filming; picture 5-notices
"$XT" key Escape sleep .3

# Two apps with two windows each, so that both have previews.
python3 -I - <<'PY' &
import ctypes as C, time
X = C.CDLL('libX11.so.6')
X.XOpenDisplay.restype = C.c_void_p
X.XDefaultRootWindow.restype = X.XCreateSimpleWindow.restype = C.c_ulong
class Hint(C.Structure): _fields_ = [('name', C.c_char_p), ('kind', C.c_char_p)]
d = C.c_void_p(X.XOpenDisplay(None))
root = C.c_ulong(X.XDefaultRootWindow(d))
for n, app in enumerate((b'Alpha', b'Alpha', b'Beta', b'Beta', b'Beta')):
    w = C.c_ulong(X.XCreateSimpleWindow(d, root, 60 + 40 * n, 60 + 30 * n, 300, 200, 0, C.c_ulong(0), C.c_ulong(0x334455)))
    X.XSetClassHint(d, w, C.byref(Hint(app.lower(), app)))
    X.XStoreName(d, w, b'%s window %d' % (app, n))
    X.XMapWindow(d, w); X.XFlush(d); time.sleep(.2)
time.sleep(60)
PY
windows=$!
"$XT" sleep 2 still; picture 6-apps
# Previews: they grow out of the app's button and glide on to the next one.
previews="440 620 1000 280"
film previews 1.6 $previews; "$XT" move 925 875; wait $filming; picture 7-previews
film glide 1.0 $previews; "$XT" move 967 875; wait $filming; picture 8-glided
shapes
"$XT" move 700 200 sleep 1

gsettings set org.cinnamon.desktop.interface enable-animations false
"$XT" sleep 1 still
film off-open 1.0 $tray; "$XT" click 1384 875; wait $filming; picture 9-off-open
film off-close 1.0 $tray; "$XT" click 1384 875; wait $filming; picture 10-off-closed
grep -i panic "$T/shell.log"
