# A pretend NetworkManager for the picture in the bar, run by mock_base.py. The
# file netbar.state says which state to show. Names are made up.
O=dbus.ObjectPath; U=dbus.UInt32
NM='org.freedesktop.NetworkManager'; R='/org/freedesktop/NetworkManager'; AC=NM+'.Connection.Active'
name=dbus.service.BusName(NM,bus)
def paths(l): return dbus.Array([O(p) for p in l],signature='o')
def active(n,kind,point='/',vpn=False):
    return Obj(R+'/ActiveConnection/%d'%n,{AC:{'Type':kind,'State':U(2),'Vpn':vpn,'SpecificObject':O(point)}}).p
point=Obj(R+'/AccessPoint/1',{NM+'.AccessPoint':{'Strength':dbus.Byte(55)}}).p
wifi=active(1,'802-11-wireless',point); cable=active(2,'802-3-ethernet'); vpn=active(3,'vpn',vpn=True)
manager=Obj(R,{NM:{'State':U(20),'Connectivity':U(1),'PrimaryConnection':O('/'),'ActiveConnections':paths([])}})
STATES={'wifi':(70,4,wifi,[wifi]),'cable':(70,4,cable,[cable]),'vpn':(70,4,vpn,[wifi,vpn]),
        'nointernet':(70,2,wifi,[wifi]),'off':(20,1,'/',[])}
def follow():
    try: state,check,primary,made=STATES[open(os.environ['T']+'/netbar.state').read().strip()]
    except (OSError,KeyError): return True
    manager.props[NM].update({'State':U(state),'Connectivity':U(check),'PrimaryConnection':O(primary),'ActiveConnections':paths(made)})
    return True
GLib.timeout_add(100,follow)
