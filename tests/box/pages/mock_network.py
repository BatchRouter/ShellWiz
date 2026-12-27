# A pretend NetworkManager and airplane switch on the private buses. Made-up names and addresses.
NM='org.freedesktop.NetworkManager'; R='/org/freedesktop/NetworkManager'; ST=R+'/Settings'
CP=NM+'.Settings.Connection'; DEV=NM+'.Device'; AC=NM+'.Connection.Active'
O=dbus.ObjectPath; U=dbus.UInt32; I=dbus.Int32; A=dbus.Array
case=open(os.environ['T']+'/network.case').read().strip() if os.path.exists(os.environ['T']+'/network.case') else ''
class NMDenied(dbus.DBusException): _dbus_error_name=NM+'.Settings.PermissionDenied'
def D(d): return dbus.Dictionary(d,signature='sv')
def paths(l): return A([O(p) for p in l],signature='o')
def bytes_(t): return A([dbus.Byte(b) for b in t],signature='y')
def profile(name,kind,extra={},used=0,**conn):
    c={'id':name,'type':kind,'uuid':'00000000-0000-0000-0000-%012d'%len(profiles),'timestamp':dbus.UInt64(used)}
    c.update(conn)
    s={'connection':c,'ipv4':{'method':'auto','address-data':A([],signature='a{sv}'),'route-data':A([],signature='a{sv}'),'dns-data':A([],signature='s')},
       'ipv6':{'method':'auto','address-data':A([],signature='a{sv}'),'route-data':A([],signature='a{sv}')}}
    s.update(extra); return s
def wifi(name,**x): return {'802-11-wireless':dict({'ssid':bytes_(name.encode()),'mode':'infrastructure'},**x)}
def psk(): return {'802-11-wireless-security':{'key-mgmt':'wpa-psk'}}
import time
now=int(time.time())
profiles={}
class Prof(Obj):
    def __init__(s,n,settings,secrets={},locked=False):
        s.settings=settings; s.secrets=secrets; s.locked=locked; super().__init__('%s/%d'%(ST,n),{})
    @dbus.service.method(CP,out_signature='a{sa{sv}}')
    def GetSettings(s): return dbus.Dictionary({k:D(v) for k,v in s.settings.items()},signature='sa{sv}')
    @dbus.service.method(CP,in_signature='s',out_signature='a{sa{sv}}')
    def GetSecrets(s,name):
        log('GetSecrets',s.p,name); return dbus.Dictionary({name:D(s.secrets.get(name,{}))},signature='sa{sv}')
    @dbus.service.method(CP,in_signature='a{sa{sv}}ua{sv}',out_signature='a{sv}')
    def Update2(s,settings,flags,args):
        log('Update2',s.p,int(flags),'refused' if s.locked else '')
        if s.locked: raise NMDenied('Insufficient privileges')
        kept=settings.get('802-11-wireless-security',{}).get('psk')
        log(' id=%s method=%s addresses=%s gateway=%s psk-kept=%s zone=%s twins=%s'%(settings['connection']['id'],settings['ipv4']['method'],
            [str(a['address']) for a in settings['ipv4'].get('address-data',[])],settings['ipv4'].get('gateway'),
            None if kept is None else str(kept)==s.secrets.get('802-11-wireless-security',{}).get('psk'),settings['connection'].get('zone'),
            [k for k in ('addresses','routes','dns') if k in settings['ipv4']]))
        s.settings={k:dict(v) for k,v in settings.items()}
        return D({})
    @dbus.service.method(CP)
    def Delete(s):
        log('Delete',s.p,'refused' if s.locked else '')
        if s.locked: raise NMDenied('Insufficient privileges')
        down(s.p); del profiles[s.p]; saved(); s.remove_from_connection()
def add(settings,secrets={},locked=False):
    add.n+=1; p=Prof(add.n,settings,secrets,locked); profiles[p.p]=p; return p.p
add.n=0
active={}
class Active(Obj): pass
def saved(): store.props[NM+'.Settings']['Connections']=paths(profiles)
def publish(): root.props[NM]['ActiveConnections']=paths([a.p for a in active.values()])
def down(prof):
    a=active.pop(prof,None)
    if a: a.remove_from_connection(); publish()
def up(prof,dev):
    down(prof)
    for q,a in list(active.items()):
        if a.dev==dev: down(q)
    up.n+=1
    a=Active('%s/ActiveConnection/%d'%(R,up.n),{AC:{'Connection':O(prof),'State':U(2),'Devices':paths([dev])}}); a.dev=dev
    active[prof]=a; publish(); return a.p
up.n=0
class Root(Obj):
    @dbus.service.method(NM,in_signature='ooo',out_signature='o')
    def ActivateConnection(s,c,d,sp):
        log('Activate',c,d)
        settings=profiles[c].settings
        if d=='/': d=R+'/Devices/'+('2' if '802-11-wireless' in settings else '1')
        if str(settings['connection']['id'])=='Far Away':
            down(c); a=Active('%s/ActiveConnection/99'%R,{AC:{'State':U(4)}}); return O(a.p)
        if str(settings.get('802-1x',{}).get('identity',''))=='nobody':
            down(c); a=Active('%s/ActiveConnection/98'%R,{AC:{'State':U(4)}}) if not hasattr(s,'failed') else s.failed
            s.failed=a; return O('%s/ActiveConnection/98'%R)
        return O(up(str(c),str(d)))
    @dbus.service.method(NM,in_signature='o')
    def DeactivateConnection(s,a):
        log('Deactivate',a)
        for q,x in list(active.items()):
            if x.p==a: down(q)
class Store(Obj):
    @dbus.service.method(NM+'.Settings',in_signature='a{sa{sv}}',out_signature='o')
    def AddConnection(s,settings):
        settings={k:dict(v) for k,v in settings.items()}
        w=settings.get('802-11-wireless',{})
        log('AddConnection',settings['connection']['id'],settings['connection']['type'],'mode=%s hidden=%s ipv4=%s'%(w.get('mode'),w.get('hidden'),settings.get('ipv4',{}).get('method')))
        for g,d in (('ipv4','auto'),('ipv6','auto')): settings.setdefault(g,{'method':d})
        if '802-1x' in settings:
            e=settings['802-1x']
            log(' key-mgmt=%s eap=%s identity=%s ssid=%s hidden=%s inner=%s'%(settings['802-11-wireless-security']['key-mgmt'],[str(x) for x in e['eap']],e['identity'],bytes(bytearray(w['ssid'])),w.get('hidden'),e.get('phase2-auth')))
        p=add(settings,{'802-11-wireless-security':{'psk':str(settings.get('802-11-wireless-security',{}).get('psk',''))}}); saved(); return O(p)
if case!='absent':
    names=dbus.service.BusName(NM,bus)
    home=add(profile('Home','802-11-wireless',dict(wifi('Home',**{'future-key':U(7)}),**psk()),used=now-200,zone='keep'),{'802-11-wireless-security':{'psk':'made-up-secret'}})
    desk=add(profile('Desk cable','802-3-ethernet',{'802-3-ethernet':{}},used=now-86400*3))
    add(profile('Far Away','802-11-wireless',dict(wifi('Far Away'),**psk()),used=now-86400*90))
    add(profile('Locked office','802-3-ethernet',{'802-3-ethernet':{}}),locked=True)
    add(profile('veth-port','802-3-ethernet',{'802-3-ethernet':{}},**{'interface-name':'veth0'}))
    root=Root(R,{NM:D({'Version':'1.46.0','Devices':paths([R+'/Devices/1',R+'/Devices/2']),'ActiveConnections':paths([]),
        'WirelessEnabled':True,'WirelessHardwareEnabled':True,'WwanEnabled':False,'State':U(70),'Connectivity':U(4)})})
    store=Store(ST,{NM+'.Settings':{}}); saved()
    W=NM+'.Device.Wireless'
    class Card(Obj):
        @dbus.service.method(W,in_signature='a{sv}')
        def RequestScan(s,o): pass
    wired_dev=Obj(R+'/Devices/1',{DEV:D({'DeviceType':U(1),'Interface':'eth0','State':U(20),'ActiveConnection':O('/'),'Ip4Config':O('/')}),NM+'.Device.Wired':D({'Speed':U(0)})})
    card=Card(R+'/Devices/2',{DEV:D({'DeviceType':U(2),'Interface':'wlan0','State':U(100),'ActiveConnection':O('/'),'Ip4Config':O('/')}),
        W:D({'AccessPoints':paths([R+'/AccessPoint/%d'%n for n in (1,2,3)]),'ActiveAccessPoint':O(R+'/AccessPoint/1'),'WirelessCapabilities':U(0x7f),'LastScan':dbus.Int64(1),'Bitrate':U(866000)})})
    aps=[Obj(R+'/AccessPoint/%d'%n,{NM+'.AccessPoint':D({'Ssid':bytes_(name),'Strength':dbus.Byte(q),'Flags':U(1),'WpaFlags':U(0),'RsnFlags':U(0x200 if name==b'campus' else 0x100)})}) for n,(name,q) in enumerate([(b'Home',88),(b'Neighbour',41),(b'campus',63)],1)]
    a=up(home,R+'/Devices/2'); card.props[DEV]['ActiveConnection']=O(a)
SD='org.cinnamon.SettingsDaemon.Rfkill'
session=dbus.bus.BusConnection(os.environ['DBUS_SESSION_BUS_ADDRESS'])
class Rfkill(dbus.service.Object):
    def __init__(s): s.p={'AirplaneMode':False,'HardwareAirplaneMode':False,'HasAirplaneMode':True}; super().__init__(session,'/org/cinnamon/SettingsDaemon/Rfkill')
    @dbus.service.method(PR,in_signature='s',out_signature='a{sv}')
    def GetAll(s,i): return D(s.p)
    @dbus.service.method(PR,in_signature='ssv')
    def Set(s,i,k,v):
        log('airplane',bool(v)); s.p[k]=bool(v)
        if case!='absent': root.put(NM,'WirelessEnabled',not v)
if case!='absent': rf=(dbus.service.BusName(SD,session),Rfkill())
