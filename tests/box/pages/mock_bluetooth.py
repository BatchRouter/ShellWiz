# Pretend BlueZ, run by mock_base.py. Device names are made up.
ADAPTER='org.bluez.Adapter1'; DEVICE='org.bluez.Device1'; BATTERY='org.bluez.Battery1'
HCI='/org/bluez/hci0'
objects={}
class Failed(dbus.DBusException): _dbus_error_name='org.bluez.Error.Failed'
class AuthFailed(dbus.DBusException): _dbus_error_name='org.bluez.Error.AuthenticationFailed'
class Canceled(dbus.DBusException): _dbus_error_name='org.bluez.Error.AuthenticationCanceled'
agents={}

class Root(dbus.service.Object):
    @dbus.service.method('org.freedesktop.DBus.ObjectManager',out_signature='a{oa{sa{sv}}}')
    def GetManagedObjects(s):
        return {dbus.ObjectPath(p):o.props for p,o in objects.items()}

class Manager(dbus.service.Object):
    @dbus.service.method('org.bluez.AgentManager1',in_signature='os',sender_keyword='sender')
    def RegisterAgent(s,path,capability,sender=None):
        log('RegisterAgent',capability); agents[sender]=path
    @dbus.service.method('org.mock.Control')
    def Block(s):
        objects[HCI].put(ADAPTER,'PowerState','off-blocked'); objects[HCI].put(ADAPTER,'Powered',False)
    @dbus.service.method('org.mock.Control')
    def Vanish(s):
        log('Vanish'); bus.release_name('org.bluez')

class Device(Obj):
    def set(s,key,value): s.put(DEVICE,key,value)
    @dbus.service.method(DEVICE)
    def Connect(s):
        log('Connect',s.p)
        if s.p.endswith('MOUSE'): raise Failed('br-connection-page-timeout')
        s.set('Connected',True)
    @dbus.service.method(DEVICE)
    def Disconnect(s):
        log('Disconnect',s.p); s.set('Connected',False)
    @dbus.service.method(DEVICE,sender_keyword='sender',async_callbacks=('ok','fail'))
    def Pair(s,ok,fail,sender=None):
        log('Pair',s.p,'agent',sender in agents)
        agent=dbus.Interface(bus.get_object(sender,agents[sender],introspect=False),'org.bluez.Agent1')
        s.fail=fail
        def paired(*_):
            s.set('Paired',True)
            def answered(who):
                return dict(reply_handler=lambda: log('AuthorizeService',who,'allowed'),
                            error_handler=lambda e: log('AuthorizeService',who,'refused',e.get_dbus_name()))
            agent.AuthorizeService(dbus.ObjectPath(s.p),'0000110b',**answered('target'))
            agent.AuthorizeService(dbus.ObjectPath(HCI+'/dev_STRANGER'),'0000110b',**answered('stranger'))
            GLib.timeout_add(300,lambda: (ok(),False)[1])
        def refused(e):
            log('agent said',e.get_dbus_name()); fail(AuthFailed('Authentication Failed'))
        if s.p.endswith('PHONE'):
            agent.RequestConfirmation(dbus.ObjectPath(s.p),dbus.UInt32(4321),reply_handler=lambda: (log('confirmed'),paired()),error_handler=refused,timeout=100)
        else:
            s.timer=None
            agent.DisplayPasskey(dbus.ObjectPath(s.p),dbus.UInt32(654321),dbus.UInt16(0),reply_handler=lambda: None,error_handler=refused)
            def typed():
                s.timer=None; log('code typed on keyboard'); paired(); return False
            s.timer=GLib.timeout_add(6000,typed)
    @dbus.service.method(DEVICE)
    def CancelPairing(s):
        log('CancelPairing',s.p)
        if getattr(s,'timer',None): GLib.source_remove(s.timer); s.timer=None
        s.fail(Canceled('Authentication Canceled'))

def device(key,alias,icon,paired=False,connected=False,battery=None,named=True):
    p=HCI+'/dev_'+key
    v={'Alias':alias,'Adapter':dbus.ObjectPath(HCI),'Paired':paired,'Connected':connected,'Trusted':paired}
    if named: v['Name']=alias
    if icon: v['Icon']=icon
    i={DEVICE:v}
    if battery is not None: i[BATTERY]={'Percentage':dbus.Byte(battery)}
    objects[p]=Device(p,i)

class Adapter(Obj):
    @dbus.service.method(ADAPTER)
    def StartDiscovery(s):
        log('StartDiscovery'); s.put(ADAPTER,'Discovering',True)
        def appear():
            if HCI+'/dev_PHONE' not in objects: device('PHONE','Example Phone','phone')
            if HCI+'/dev_KEYS' not in objects: device('KEYS','Example Keyboard','input-keyboard')
            if HCI+'/dev_NONAME' not in objects: device('NONAME','00-00-00-00-00-00',None,named=False)
            return False
        GLib.timeout_add(700,appear)
    @dbus.service.method(ADAPTER)
    def StopDiscovery(s):
        log('StopDiscovery'); s.put(ADAPTER,'Discovering',False)
    @dbus.service.method(ADAPTER,in_signature='o')
    def RemoveDevice(s,path):
        log('RemoveDevice',path); objects.pop(str(path)).remove_from_connection()

name=dbus.service.BusName('org.bluez',bus)
root=Root(bus,'/')
manager=Manager(bus,'/org/bluez')
objects[HCI]=Adapter(HCI,{ADAPTER:{'Powered':True,'PowerState':'on','Discovering':False,'Alias':'Example Computer','Discoverable':False,'DiscoverableTimeout':dbus.UInt32(180)}})
device('HEADSET','Example Headset','audio-headset',paired=True,connected=True,battery=80)
device('MOUSE','Example Mouse','input-mouse',paired=True)
