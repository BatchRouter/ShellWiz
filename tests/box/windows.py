#!/usr/bin/python3 -I
"""windows.py COUNT GAP SECONDS: opens small windows of made-up apps, one every GAP seconds, and closes them again in the same way."""
import ctypes as C, sys, time
X = C.CDLL('libX11.so.6')
X.XOpenDisplay.restype = C.c_void_p
X.XDefaultRootWindow.restype = X.XCreateSimpleWindow.restype = C.c_ulong
class Hint(C.Structure): _fields_ = [('name', C.c_char_p), ('kind', C.c_char_p)]
count, gap, seconds = int(sys.argv[1]), float(sys.argv[2]), float(sys.argv[3])
d = C.c_void_p(X.XOpenDisplay(None))
root = C.c_ulong(X.XDefaultRootWindow(d))
made = []
for n in range(count):
    w = C.c_ulong(X.XCreateSimpleWindow(d, root, 60 + 40 * n, 60 + 30 * n, 300, 200, 0, C.c_ulong(0), C.c_ulong(0x334455)))
    X.XSetClassHint(d, w, C.byref(Hint(b'app%d' % n, b'App%d' % n)))
    X.XStoreName(d, w, b'App %d' % n)
    X.XMapWindow(d, w); X.XFlush(d); made.append(w); time.sleep(gap)
time.sleep(seconds)
for w in made:
    X.XDestroyWindow(d, w); X.XFlush(d); time.sleep(gap)
