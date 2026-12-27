#!/usr/bin/python3 -I
"""Says whether the keyboard of the box display can be grabbed."""
import ctypes as C, os, sys
assert os.environ.get('DISPLAY') in (':49', ':40'), 'only on a box display'
X = C.CDLL('libX11.so.6'); X.XOpenDisplay.restype = C.c_void_p
d = C.c_void_p(X.XOpenDisplay(None)); X.XDefaultRootWindow.restype = C.c_ulong
X.XGrabKeyboard.argtypes = [C.c_void_p, C.c_ulong, C.c_int, C.c_int, C.c_int, C.c_ulong]
status = X.XGrabKeyboard(d, X.XDefaultRootWindow(d), 0, 1, 1, 0)
X.XUngrabKeyboard(d, 0); X.XFlush(d)
print(sys.argv[1], 'keyboard', 'free' if status == 0 else f'HELD ({status})')
