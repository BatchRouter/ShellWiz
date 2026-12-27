#!/usr/bin/python3 -I
# scroll.py X Y NOTCHES: turns the mouse wheel at a point, down when positive.
import ctypes as C, sys, time
X=C.CDLL('libX11.so.6'); T=C.CDLL('libXtst.so.6')
X.XOpenDisplay.restype=C.c_void_p; d=C.c_void_p(X.XOpenDisplay(None))
x,y,n=map(int,sys.argv[1:])
T.XTestFakeMotionEvent(d,-1,x,y,0); X.XFlush(d); time.sleep(.2)
for _ in range(abs(n)):
    b=5 if n>0 else 4
    T.XTestFakeButtonEvent(d,b,1,0); T.XTestFakeButtonEvent(d,b,0,0); X.XFlush(d); time.sleep(.08)
time.sleep(.6)
