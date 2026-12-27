# Pretend PackageKit. Scenario files in this folder: updates.absent, updates.busy, updates.refused
T_DIR=os.path.dirname(os.path.abspath(__file__))
def flag(n): return os.path.exists(os.path.join(T_DIR,n))
K='org.freedesktop.PackageKit'; TX=K+'.Transaction'
S={'updated':False,'n':0}
UPDATES=[(5,'editor;2.4-1;amd64;main','A small text editor'),(8,'openssl;3.0.13-0ubuntu3.5;amd64;security','Secure Sockets Layer toolkit'),
 (8,'libssl3;3.0.13-0ubuntu3.5;amd64;security','Secure Sockets Layer libraries'),(6,'mail-reader;128.1;amd64;main','Read and write mail'),(9,'graphics-stack;24.2;amd64;main','Graphics libraries')]
class Kit(Obj):
    @dbus.service.method(K,out_signature='o')
    def CreateTransaction(s):
        S['n']+=1; p='/tx/%d'%S['n']; Tx(p,{TX:{'Status':1,'Percentage':101}}); return dbus.ObjectPath(p)
    @dbus.service.method(K,in_signature='u',out_signature='u')
    def GetTimeSinceAction(s,r): return 7260
class Tx(Obj):
    @dbus.service.method(TX,in_signature='as')
    def SetHints(s,h): pass
    def later(s,steps,delay=40):
        def run():
            if not steps: return False
            steps.pop(0)(); return True
        GLib.timeout_add(delay,run)
    @dbus.service.signal(TX,signature='uss')
    def Package(s,i,p,m): pass
    @dbus.service.signal(TX,signature='suu')
    def ItemProgress(s,i,st,p): pass
    @dbus.service.signal(TX,signature='us')
    def ErrorCode(s,c,d): pass
    @dbus.service.signal(TX,signature='us')
    def RequireRestart(s,t,p): pass
    @dbus.service.signal(TX,signature='uu')
    def Finished(s,e,r): pass
    @dbus.service.method(TX,in_signature='t')
    def GetUpdates(s,f):
        rows=[r for r in UPDATES if r[0]==9] if S['updated'] else UPDATES
        s.later([lambda r=r: s.Package(*r) for r in rows]+[lambda: s.Finished(1,1)],5)
    @dbus.service.method(TX,in_signature='b')
    def RefreshCache(s,force):
        log('RefreshCache',bool(force))
        if flag('updates.busy'): s.later([lambda: s.ErrorCode(26,'E: Could not get lock'), lambda: s.Finished(2,1)]); return
        s.later([lambda: s.Finished(1,1)],600)
    @dbus.service.method(TX,in_signature='tas')
    def UpdatePackages(s,flags,ids):
        log('UpdatePackages',int(flags),' '.join(str(i).split(';')[0] for i in ids))
        if int(flags)&4:
            steps=[lambda i=i: s.Package(11,i,'') for i in ids]
            steps+=[lambda: s.Package(13,'old-library;1.0;amd64;installed',''), lambda: s.Package(12,'new-library;2.0;amd64;main',''), lambda: s.Finished(1,1)]
            s.later(steps,5); return
        if flag('updates.refused'): raise dbus.DBusException('no',name=TX+'.RefusedByPolicy')
        def prog(p,name): s.put(TX,'Status',dbus.UInt32(10)); s.put(TX,'Percentage',dbus.UInt32(p)); s.ItemProgress(name+';1;amd64;main',10,p)
        def done(): S['updated']=True; s.RequireRestart(4,'openssl;3;amd64;security'); s.Finished(1,1)
        s.later([lambda: prog(10,'editor'), lambda: prog(45,'openssl'), lambda: prog(70,'mail-reader'), lambda: prog(90,'libssl3'), done],3000)
if os.environ.get('PAGE','').startswith('updates') and not flag('updates.absent'):
    n2=dbus.service.BusName(K,bus); Kit('/org/freedesktop/PackageKit',{})
