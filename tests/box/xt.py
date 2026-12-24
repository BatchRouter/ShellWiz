#!/usr/bin/python3 -I
"""xt.py click X Y | rclick X Y | move X Y | dclick X Y | drag X Y X2 Y2 [hold FILE] | type TEXT | key NAME | shot FILE | sleep S  (any sequence), on $DISPLAY via XTEST"""
import ctypes as C, sys, time, subprocess
X=C.CDLL('libX11.so.6'); T=C.CDLL('libXtst.so.6')
X.XOpenDisplay.restype=C.c_void_p; X.XStringToKeysym.restype=C.c_ulong; X.XStringToKeysym.argtypes=[C.c_char_p]; X.XKeysymToKeycode.argtypes=[C.c_void_p,C.c_ulong]; X.XKeysymToKeycode.restype=C.c_ubyte
d=C.c_void_p(X.XOpenDisplay(None)); a=sys.argv[1:]
f=lambda:(X.XFlush(d),time.sleep(.06))
def key(n):
    mods=n.split('+'); cs=[X.XKeysymToKeycode(d,X.XStringToKeysym(k.encode())) for k in mods]
    for c in cs: T.XTestFakeKeyEvent(d,c,1,0)
    f()
    for c in cs[::-1]: T.XTestFakeKeyEvent(d,c,0,0)
    f()
while a:
    c=a.pop(0)
    if c in('click','rclick','move'):
        x,y=int(a.pop(0)),int(a.pop(0)); T.XTestFakeMotionEvent(d,-1,x,y,0); f(); time.sleep(.12)
        if c!='move':
            b=3 if c=='rclick' else 1; T.XTestFakeButtonEvent(d,b,1,0); f(); T.XTestFakeButtonEvent(d,b,0,0); f()
    elif c=='dclick':
        x,y=int(a.pop(0)),int(a.pop(0)); T.XTestFakeMotionEvent(d,-1,x,y,0); f(); time.sleep(.12)
        for _ in (0,1): T.XTestFakeButtonEvent(d,1,1,0); f(); T.XTestFakeButtonEvent(d,1,0,0); f()
    elif c=='drag':
        x,y,u,v=(int(a.pop(0)) for _ in range(4)); T.XTestFakeMotionEvent(d,-1,x,y,0); f(); time.sleep(.1); T.XTestFakeButtonEvent(d,1,1,0); f()
        for i in range(1,9): T.XTestFakeMotionEvent(d,-1,x+(u-x)*i//8,y+(v-y)*i//8,0); f(); time.sleep(.05)
        if a and a[0]=='hold': a.pop(0); subprocess.run([sys.argv[0],'shot',a.pop(0)])
        time.sleep(.15); T.XTestFakeButtonEvent(d,1,0,0); f()
    elif c in('press','release'): T.XTestFakeButtonEvent(d,1,c=='press',0); f()
    elif c=='type':
        for ch in a.pop(0): key({' ':'space'}.get(ch,ch))
    elif c=='key': key(a.pop(0))
    elif c=='sleep': time.sleep(float(a.pop(0)))
    elif c=='shot':
        import struct,zlib; p=a.pop(0)
        class I(C.Structure): _fields_=[('w',C.c_int),('h',C.c_int),('xo',C.c_int),('fmt',C.c_int),('data',C.c_void_p),('bo',C.c_int),('bu',C.c_int),('bbo',C.c_int),('pad',C.c_int),('depth',C.c_int),('bpl',C.c_int),('bpp',C.c_int)]
        X.XGetImage.restype=C.POINTER(I); X.XGetImage.argtypes=[C.c_void_p,C.c_ulong,C.c_int,C.c_int,C.c_uint,C.c_uint,C.c_ulong,C.c_int]
        X.XDefaultRootWindow.restype=C.c_ulong; X.XDefaultRootWindow.argtypes=[C.c_void_p]
        r=X.XDefaultRootWindow(d); g=[C.c_ulong()]+[C.c_int() for _ in range(6)]; X.XGetGeometry(d,C.c_ulong(r),*[C.byref(v) for v in g]); w,hh=g[3].value,g[4].value
        im=X.XGetImage(d,r,0,0,w,hh,0xffffffff,2).contents; raw=C.string_at(im.data,im.bpl*hh); bpp=im.bpp//8; bpl=im.bpl
        def row(y):
            b=raw[y*bpl:y*bpl+w*bpp]; o=bytearray(w*3+1); o[1::3]=b[2::bpp]; o[2::3]=b[1::bpp]; o[3::3]=b[0::bpp]; return bytes(o)
        ch=lambda t,b: struct.pack('>I',len(b))+t+b+struct.pack('>I',zlib.crc32(t+b))
        open(p,'wb').write(b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',w,hh,8,2,0,0,0))+ch(b'IDAT',zlib.compress(b''.join(map(row,range(hh))),6))+ch(b'IEND',b''))
