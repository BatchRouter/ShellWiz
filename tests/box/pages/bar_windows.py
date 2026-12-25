"""bar_windows.py NAME:COUNT ... [at=X,Y,W,H] [max] [full] [urgent]: windows of made-up apps that stay open."""
import ctypes as C, sys, time
X = C.CDLL('libX11.so.6')
X.XOpenDisplay.restype = C.c_void_p
X.XDefaultRootWindow.restype = X.XCreateSimpleWindow.restype = X.XInternAtom.restype = C.c_ulong
class Hint(C.Structure): _fields_ = [('name', C.c_char_p), ('kind', C.c_char_p)]
class WmHints(C.Structure):
    _fields_ = [('flags', C.c_long), ('input', C.c_int), ('state', C.c_int), ('pixmap', C.c_ulong),
                ('window', C.c_ulong), ('x', C.c_int), ('y', C.c_int), ('mask', C.c_ulong), ('group', C.c_ulong)]
d = C.c_void_p(X.XOpenDisplay(None))
root = C.c_ulong(X.XDefaultRootWindow(d))
atom = lambda name: C.c_ulong(X.XInternAtom(d, name, 0))
options = [a for a in sys.argv[1:] if ':' not in a]
x, y, width, height = next((map(int, a[3:].split(',')) for a in options if a.startswith('at=')), (200, 100, 300, 200))
made = 0
for spec in (a for a in sys.argv[1:] if ':' in a):
    name, count = spec.split(':')
    for n in range(int(count)):
        w = C.c_ulong(X.XCreateSimpleWindow(d, root, x + 30 * made, y + 20 * made, width, height, 0, C.c_ulong(0), C.c_ulong(0x334455)))
        X.XSetClassHint(d, w, C.byref(Hint(name.lower().encode(), name.encode())))
        X.XStoreName(d, w, b'%s document %d' % (name.encode(), n + 1))
        if 'max' in options:
            states = (C.c_ulong * 2)(atom(b'_NET_WM_STATE_MAXIMIZED_VERT'), atom(b'_NET_WM_STATE_MAXIMIZED_HORZ'))
            X.XChangeProperty(d, w, atom(b'_NET_WM_STATE'), C.c_ulong(4), 32, 0, states, 2)
        if 'full' in options:
            states = (C.c_ulong * 1)(atom(b'_NET_WM_STATE_FULLSCREEN'))
            X.XChangeProperty(d, w, atom(b'_NET_WM_STATE'), C.c_ulong(4), 32, 0, states, 1)
        X.XMapWindow(d, w)
        if 'urgent' in options:
            X.XSetWMHints(d, w, C.byref(WmHints(flags=1 << 8)))
        X.XFlush(d); made += 1; time.sleep(.15)
        # The window manager places new windows itself, so move them after.
        if any(a.startswith('at=') for a in options):
            time.sleep(.3); X.XMoveWindow(d, w, x, y); X.XFlush(d)
time.sleep(120)
