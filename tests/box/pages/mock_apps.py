K='org.freedesktop.PackageKit'; TX=K+'.Transaction'; N=[0]
class Kit(Obj):
    @dbus.service.method(K,out_signature='o')
    def CreateTransaction(s):
        N[0]+=1; p='/tx/%d'%N[0]; Tx(p,{TX:{'Status':1}}); return dbus.ObjectPath(p)
class Tx(Obj):
    @dbus.service.method(TX,in_signature='as')
    def SetHints(s,h): pass
    @dbus.service.signal(TX,signature='uss')
    def Package(s,i,p,m): pass
    @dbus.service.signal(TX,signature='uu')
    def Finished(s,e,r): pass
    def say(s,rows,delay):
        def run():
            for r in rows: s.Package(*r)
            s.Finished(1,1); return False
        GLib.timeout_add(delay,run)
    @dbus.service.method(TX,in_signature='tas')
    def SearchFiles(s,f,names):
        log('SearchFiles',int(f),' '.join(names)); n=os.path.basename(names[0]).split('.desktop')[0].split('.')[-1].lower()
        s.say([(1,n+';1.0;amd64;installed','')],150)
    @dbus.service.method(TX,in_signature='tasbb')
    def RemovePackages(s,f,ids,deps,auto):
        log('RemovePackages',int(f),' '.join(ids),bool(deps),bool(auto))
        if int(f)&4: s.say([(13,'helper-library;2.0;amd64;installed','')]+[(13,i,'') for i in ids],150)
        else: s.say([],1500)
n9=dbus.service.BusName(K,bus); Kit('/org/freedesktop/PackageKit',{})
