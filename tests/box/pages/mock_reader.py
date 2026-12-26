# Pretend PackageKit that knows a game and the text reader. To install the
# reader is to put READER at its place in $HOME/programs.
K='org.freedesktop.PackageKit'; TX=K+'.Transaction'
class Kit(Obj):
    n=0
    @dbus.service.method(K,out_signature='o')
    def CreateTransaction(s):
        s.n+=1; p='/tx/%d'%s.n; Tx(p,{TX:{'Status':1,'Percentage':101}}); return dbus.ObjectPath(p)
class Tx(Obj):
    def later(s,steps,delay=5):
        def run():
            if not steps: return False
            steps.pop(0)(); return True
        GLib.timeout_add(delay,run)
    @dbus.service.method(TX,in_signature='as')
    def SetHints(s,h): pass
    @dbus.service.signal(TX,signature='uss')
    def Package(s,i,p,m): pass
    @dbus.service.signal(TX,signature='us')
    def ErrorCode(s,c,d): pass
    @dbus.service.signal(TX,signature='uu')
    def Finished(s,e,r): pass
    @dbus.service.method(TX,in_signature='tas')
    def Resolve(s,f,names):
        log('Resolve',' '.join(names))
        known=[n for n in ('tesseract','tesseract-ocr','tesseract-ocr-eng','tesseract-ocr-swe') if n in names]
        s.later([lambda n=n: s.Package(3,n+';1;amd64;main','') for n in known]+[lambda: s.Finished(1,1)])
    @dbus.service.method(TX,in_signature='tas')
    def InstallPackages(s,flags,ids):
        log('InstallPackages',int(flags),' '.join(i.split(';')[0] for i in ids))
        if os.path.exists(os.path.expanduser('~/refused')):
            s.later([lambda: s.ErrorCode(48,''), lambda: s.Finished(2,1)]); return
        def done():
            place=os.path.expanduser('~/programs/tesseract')
            open(place,'w').write('#!/bin/sh\nexport LD_LIBRARY_PATH=$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu TESSDATA_PREFIX=$LABWC_ROOT/usr/share/tesseract-ocr/5/tessdata\nexec "$LABWC_ROOT/usr/bin/tesseract" "$@"\n')
            os.chmod(place,0o755); s.Finished(1,1)
        s.later([done],1500)
name=dbus.service.BusName(K,bus); Kit('/org/freedesktop/PackageKit',{})
