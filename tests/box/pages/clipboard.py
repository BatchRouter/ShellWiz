#!/usr/bin/python3 -I
"""clipboard.py TYPE FILE: writes what is on the clipboard of $DISPLAY into the file."""
import ctypes as C, sys, time
X = C.CDLL('libX11.so.6')
X.XOpenDisplay.restype = C.c_void_p
for name in ('XDefaultRootWindow', 'XCreateSimpleWindow', 'XInternAtom'):
    getattr(X, name).restype = C.c_ulong
d = C.c_void_p(X.XOpenDisplay(None))
atom = lambda n: C.c_ulong(X.XInternAtom(d, n.encode(), 0))
w = C.c_ulong(X.XCreateSimpleWindow(d, C.c_ulong(X.XDefaultRootWindow(d)), 0, 0, 1, 1, 0, C.c_ulong(0), C.c_ulong(0)))
prop = atom('PASTED')
X.XConvertSelection(d, atom('CLIPBOARD'), atom(sys.argv[1]), prop, w, C.c_ulong(0))
event = (C.c_long * 24)()
for _ in range(50):
    if X.XCheckTypedWindowEvent(d, w, 31, event):
        break
    time.sleep(.1)
kind, fmt, n, left, data = C.c_ulong(), C.c_int(), C.c_ulong(), C.c_ulong(), C.c_void_p()
X.XGetWindowProperty(d, w, prop, C.c_long(0), C.c_long(1 << 24), 0, C.c_ulong(0), C.byref(kind), C.byref(fmt), C.byref(n), C.byref(left), C.byref(data))
open(sys.argv[2], 'wb').write(C.string_at(data, n.value) if n.value else b'')
