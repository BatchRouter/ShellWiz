#!/usr/bin/python3 -I
"""xt.py click X Y | rclick X Y | mclick X Y | move X Y | dclick X Y | drag X Y X2 Y2 [hold FILE] | rdrag X Y X2 Y2 | type TEXT | key NAME | down KEY | up KEY | shot FILE | still [LONGEST] | focus | sleep S  (any sequence), on $DISPLAY via XTEST"""
import ctypes as C, sys, time, subprocess
X=C.CDLL('libX11.so.6'); T=C.CDLL('libXtst.so.6')
X.XOpenDisplay.restype=C.c_void_p; X.XStringToKeysym.restype=C.c_ulong; X.XStringToKeysym.argtypes=[C.c_char_p]; X.XKeysymToKeycode.argtypes=[C.c_void_p,C.c_ulong]; X.XKeysymToKeycode.restype=C.c_ubyte
X.XKeycodeToKeysym.restype=C.c_ulong; X.XKeycodeToKeysym.argtypes=[C.c_void_p,C.c_ubyte,C.c_int]
d=C.c_void_p(X.XOpenDisplay(None)); a=sys.argv[1:]
f=lambda:(X.XFlush(d),time.sleep(.06))
class I(C.Structure): _fields_=[('w',C.c_int),('h',C.c_int),('xo',C.c_int),('fmt',C.c_int),('data',C.c_void_p),('bo',C.c_int),('bu',C.c_int),('bbo',C.c_int),('pad',C.c_int),('depth',C.c_int),('bpl',C.c_int),('bpp',C.c_int)]
X.XGetImage.restype=C.POINTER(I); X.XGetImage.argtypes=[C.c_void_p,C.c_ulong,C.c_int,C.c_int,C.c_uint,C.c_uint,C.c_ulong,C.c_int]
X.XDestroyImage.argtypes=[C.c_void_p]; X.XDefaultRootWindow.restype=C.c_ulong; X.XDefaultRootWindow.argtypes=[C.c_void_p]
def grab():
    r=X.XDefaultRootWindow(d); g=[C.c_ulong()]+[C.c_int() for _ in range(6)]; X.XGetGeometry(d,C.c_ulong(r),*[C.byref(v) for v in g]); w,h=g[3].value,g[4].value
    p=X.XGetImage(d,r,0,0,w,h,0xffffffff,2); im=p.contents; raw=C.string_at(im.data,im.bpl*h); found=(w,h,im.bpp//8,im.bpl,raw); im.data=None; X.XDestroyImage(p); return found
def moved(one,other):
    """Whether more than a blinking text cursor has changed."""
    if one==other: return False
    (w,h,bpp,bpl),a,b=one[:4],one[4],other[4]
    if one[:4]!=other[:4]: return True
    rows=[y*bpl for y in range(h) if a[y*bpl:y*bpl+w*bpp]!=b[y*bpl:y*bpl+w*bpp]]
    if not rows: return False
    if rows[-1]-rows[0]>40*bpl: return True
    columns=[at//bpp for y in rows for at in range(w*bpp) if a[y+at]!=b[y+at]]
    return max(columns)-min(columns)>4
def key(n):
    mods=n.split('+'); cs=[X.XKeysymToKeycode(d,X.XStringToKeysym(k.encode())) for k in mods]
    for c in cs: T.XTestFakeKeyEvent(d,c,1,0)
    f()
    for c in cs[::-1]: T.XTestFakeKeyEvent(d,c,0,0)
    f()
while a:
    c=a.pop(0)
    if c in('click','rclick','mclick','move'):
        x,y=int(a.pop(0)),int(a.pop(0)); T.XTestFakeMotionEvent(d,-1,x,y,0); f(); time.sleep(.12)
        if c!='move':
            b={'click':1,'mclick':2,'rclick':3}[c]; T.XTestFakeButtonEvent(d,b,1,0); f(); time.sleep(.05); T.XTestFakeButtonEvent(d,b,0,0); f()
    elif c=='dclick':
        x,y=int(a.pop(0)),int(a.pop(0)); T.XTestFakeMotionEvent(d,-1,x,y,0); f(); time.sleep(.12)
        for _ in (0,1): T.XTestFakeButtonEvent(d,1,1,0); f(); T.XTestFakeButtonEvent(d,1,0,0); f()
    elif c in('drag','rdrag'):
        b=1 if c=='drag' else 3; x,y,u,v=(int(a.pop(0)) for _ in range(4)); T.XTestFakeMotionEvent(d,-1,x,y,0); f(); time.sleep(.1); T.XTestFakeButtonEvent(d,b,1,0); f()
        for i in range(1,9): T.XTestFakeMotionEvent(d,-1,x+(u-x)*i//8,y+(v-y)*i//8,0); f(); time.sleep(.05)
        if a and a[0]=='hold': a.pop(0); subprocess.run([sys.argv[0],'shot',a.pop(0)])
        time.sleep(.15); T.XTestFakeButtonEvent(d,b,0,0); f()
    elif c in('press','release'): T.XTestFakeButtonEvent(d,1,c=='press',0); f()
    elif c=='type':
        # The number of a Latin character is also the number of its key symbol.
        for ch in a.pop(0):
            code=X.XKeysymToKeycode(d,ord(ch)); shift=X.XKeycodeToKeysym(d,code,0)!=ord(ch)
            if shift: T.XTestFakeKeyEvent(d,X.XKeysymToKeycode(d,0xffe1),1,0)
            T.XTestFakeKeyEvent(d,code,1,0); T.XTestFakeKeyEvent(d,code,0,0)
            if shift: T.XTestFakeKeyEvent(d,X.XKeysymToKeycode(d,0xffe1),0,0)
            f()
    elif c=='wheel':
        # Down with a number above zero, up with one below.
        turns=int(a.pop(0))
        for _ in range(abs(turns)):
            for down in (1,0): T.XTestFakeButtonEvent(d,5 if turns>0 else 4,down,0)
            f(); time.sleep(.02)
    elif c=='key': key(a.pop(0))
    elif c in('down','up'): T.XTestFakeKeyEvent(d,X.XKeysymToKeycode(d,X.XStringToKeysym(a.pop(0).encode())),c=='down',0); f()
    elif c=='focus':
        # Gives the keyboard to the uppermost window. Nothing else does that in the box.
        n=C.c_uint(); r=C.c_ulong(); p=C.c_ulong(); k=C.POINTER(C.c_ulong)(); X.XQueryTree(d,C.c_ulong(X.XDefaultRootWindow(d)),C.byref(r),C.byref(p),C.byref(k),C.byref(n))
        if n.value: X.XSetInputFocus(d,C.c_ulong(k[n.value-1]),1,C.c_ulong(0)); f()
    elif c=='sleep': time.sleep(float(a.pop(0)))
    elif c=='still':
        # Until nothing has changed for a while, so that pictures do not depend on how busy the computer is.
        longest=float(a.pop(0)) if a and a[0].replace('.','',1).isdigit() else 5; start=since=time.time(); last=grab()
        while time.time()-since<.6 and time.time()-start<longest:
            time.sleep(.1); now=grab()
            if moved(last,now): last,since=now,time.time()
    elif c=='shot':
        import struct,zlib; p=a.pop(0); w,hh,bpp,bpl,raw=grab()
        def row(y):
            b=raw[y*bpl:y*bpl+w*bpp]; o=bytearray(w*3+1); o[1::3]=b[2::bpp]; o[2::3]=b[1::bpp]; o[3::3]=b[0::bpp]; return bytes(o)
        ch=lambda t,b: struct.pack('>I',len(b))+t+b+struct.pack('>I',zlib.crc32(t+b))
        open(p,'wb').write(b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',w,hh,8,2,0,0,0))+ch(b'IDAT',zlib.compress(b''.join(map(row,range(hh))),6))+ch(b'IEND',b''))
