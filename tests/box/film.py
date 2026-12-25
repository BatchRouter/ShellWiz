#!/usr/bin/python3 -I
"""film.py OUT SECONDS X Y W H: grabs the region as fast as it can; writes changed frames as one tiled PNG and prints when each change came."""
import ctypes as C,sys,time,struct,zlib
X=C.CDLL('libX11.so.6'); X.XOpenDisplay.restype=C.c_void_p; X.XDefaultRootWindow.restype=C.c_ulong; X.XDefaultRootWindow.argtypes=[C.c_void_p]
class I(C.Structure): _fields_=[('w',C.c_int),('h',C.c_int),('xo',C.c_int),('fmt',C.c_int),('data',C.c_void_p),('bo',C.c_int),('bu',C.c_int),('bbo',C.c_int),('pad',C.c_int),('depth',C.c_int),('bpl',C.c_int),('bpp',C.c_int)]
X.XGetImage.restype=C.POINTER(I); X.XGetImage.argtypes=[C.c_void_p,C.c_ulong,C.c_int,C.c_int,C.c_uint,C.c_uint,C.c_ulong,C.c_int]; X.XFree.argtypes=[C.c_void_p]
d=C.c_void_p(X.XOpenDisplay(None)); r=X.XDefaultRootWindow(d); out,sec=sys.argv[1],float(sys.argv[2]); x,y,w,h=map(int,sys.argv[3:7])
fr=[];t0=time.time();n=0
while time.time()-t0<sec:
    p=X.XGetImage(d,r,x,y,w,h,0xffffffff,2); im=p.contents; b=C.string_at(im.data,im.bpl*h); bpl=im.bpl; X.XFree(im.data); X.XFree(p); n+=1
    if not fr or b!=fr[-1][1]: fr.append((time.time()-t0,b))
    time.sleep(.004)
print(out.split('/')[-1],'grabs',n,'changes at ms',[round(t*1000) for t,_ in fr[1:]])
k=3; fr=[fr[0]]+fr[1:11]; W=w//k; H=h//k; rows=[]
for yy in range(H):
    line=bytearray()
    for _,b in fr:
        s=b[yy*k*bpl:yy*k*bpl+w*4]; px=bytearray(W*3); px[0::3]=s[2::4*k][:W]; px[1::3]=s[1::4*k][:W]; px[2::3]=s[0::4*k][:W]; line+=px
    rows.append(b'\0'+bytes(line))
ch=lambda t,b: struct.pack('>I',len(b))+t+b+struct.pack('>I',zlib.crc32(t+b))
open(out,'wb').write(b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',W*len(fr),H,8,2,0,0,0))+ch(b'IDAT',zlib.compress(b''.join(rows),6))+ch(b'IEND',b''))
