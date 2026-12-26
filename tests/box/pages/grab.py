#!/usr/bin/python3 -I
"""grab.py FILE COUNT: holds the keyboard of $DISPLAY, as a lock screen does,
until COUNT keys were pressed and a moment more. Writes how many came."""
import ctypes as C, sys, time

X = C.CDLL('libX11.so.6')
X.XOpenDisplay.restype = C.c_void_p
X.XDefaultRootWindow.restype = C.c_ulong
d = C.c_void_p(X.XOpenDisplay(None))
root = C.c_ulong(X.XDefaultRootWindow(d))
X.XGrabKeyboard(d, root, 0, 1, 1, C.c_ulong(0))
event = (C.c_long * 24)()
count, end = 0, time.time() + 10
while time.time() < end:
    while X.XPending(d):
        X.XNextEvent(d, event)
        # A key was pressed.
        if C.cast(event, C.POINTER(C.c_int))[0] == 2:
            count += 1
            if count == int(sys.argv[2]):
                end = time.time() + 2
    time.sleep(.02)
with open(sys.argv[1], 'w') as file:
    file.write(str(count))
