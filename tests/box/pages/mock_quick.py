# Pretend network, Bluetooth, power and battery services for the quick panel, run
# by mock_base.py. Bluetooth refuses to be switched. Names are made up.
O=dbus.ObjectPath; U=dbus.UInt32
def paths(l): return dbus.Array([O(p) for p in l],signature='o')
NM='org.freedesktop.NetworkManager'; R='/org/freedesktop/NetworkManager'
AC=NM+'.Connection.Active'; CP=NM+'.Settings.Connection'
names=[dbus.service.BusName(n,bus) for n in (NM,'org.bluez','org.freedesktop.UPower','org.freedesktop.UPower.PowerProfiles')]
class Profile(Obj):
    @dbus.service.method(CP,out_signature='a{sa{sv}}')
    def GetSettings(s):
        return {'connection':{'id':'Example spot','type':'802-11-wireless'},'802-11-wireless':{'mode':'ap'}}
spot=Profile(R+'/Settings/1',{})
class Store(dbus.service.Object):
    @dbus.service.method(NM+'.Settings',out_signature='ao')
    def ListConnections(s): return paths([spot.p])
store=Store(bus,R+'/Settings')
class Network(Obj):
    @dbus.service.method(NM,in_signature='ooo',out_signature='o')
    def ActivateConnection(s,c,d,sp):
        log('Activate',c)
        s.link=Obj(R+'/ActiveConnection/1',{AC:{'Connection':O(c),'State':U(2)}})
        s.put(NM,'ActiveConnections',paths([s.link.p])); return O(s.link.p)
    @dbus.service.method(NM,in_signature='o')
    def DeactivateConnection(s,a):
        log('Deactivate',a); s.put(NM,'ActiveConnections',paths([])); s.link.remove_from_connection()
network=Network(R,{NM:{'Devices':paths([R+'/Devices/2']),'ActiveConnections':paths([]),'Connectivity':U(4),'State':U(70),
    'WirelessEnabled':True,'WirelessHardwareEnabled':True}})
card=Obj(R+'/Devices/2',{NM+'.Device':{'DeviceType':U(2)},NM+'.Device.Wireless':{'WirelessCapabilities':U(0x40)}})
class Root(dbus.service.Object):
    @dbus.service.method('org.freedesktop.DBus.ObjectManager',out_signature='a{oa{sa{sv}}}')
    def GetManagedObjects(s): return {O(adapter.p):adapter.props}
class Adapter(Obj):
    @dbus.service.method(PR,in_signature='ssv')
    def Set(s,i,k,v):
        log('set',s.p,k,v,'refused'); raise Denied('Access denied')
root=Root(bus,'/')
adapter=Adapter('/org/bluez/hci0',{'org.bluez.Adapter1':{'Powered':False}})
PP='org.freedesktop.UPower.PowerProfiles'
profiles=Obj('/org/freedesktop/UPower/PowerProfiles',{PP:{'ActiveProfile':'balanced',
    'Profiles':dbus.Array([dbus.Dictionary({'Profile':n},signature='sv') for n in ('power-saver','balanced','performance')],signature='a{sv}')}})
UP='org.freedesktop.UPower'; DEV=UP+'.Device'
def battery(path,kind,level,state,model='',**more):
    values={'Type':U(kind),'IsPresent':True,'Percentage':dbus.Double(level),'State':U(state),'Model':model}
    values.update(more)
    return Obj(path,{DEV:values})
D='/org/freedesktop/UPower/devices/'
if not os.path.exists(os.environ['T']+'/no-battery'):
    display=battery(D+'DisplayDevice',2,64,2,TimeToEmpty=dbus.Int64(8100))
    all_batteries=[battery(D+'battery_BAT0',2,64,2,TimeToEmpty=dbus.Int64(8100),Capacity=dbus.Double(91)),
        battery(D+'mouse',5,40,2,'Example Mouse'),battery(D+'headset',17,85,1,'Example Headset',TimeToFull=dbus.Int64(1500))]
else:
    display=battery(D+'DisplayDevice',0,0,0); all_batteries=[]
class Upower(Obj):
    @dbus.service.method(UP,out_signature='ao')
    def EnumerateDevices(s): return paths([b.p for b in all_batteries])
upower=Upower('/org/freedesktop/UPower',{UP:{'LidIsPresent':True}})
KB=UP+'.KbdBacklight'
class Light(dbus.service.Object):
    level=0
    @dbus.service.method(KB,out_signature='i')
    def GetMaxBrightness(s): return 3
    @dbus.service.method(KB,out_signature='i')
    def GetBrightness(s): return s.level
    @dbus.service.method(KB,in_signature='i')
    def SetBrightness(s,v): log('SetBrightness',int(v)); s.level=int(v)
light=Light(bus,'/org/freedesktop/UPower/KbdBacklight')

# Players on the session bus, each on its own connection: one playing with a
# cover, one paused.
from PIL import Image, ImageDraw
cover=os.environ['T']+'/cover.png'
picture=Image.new('RGB',(200,200),(200,90,60)); ImageDraw.Draw(picture).ellipse((50,50,150,150),fill=(240,200,90)); picture.save(cover)
MP='org.mpris.MediaPlayer2'; PL=MP+'.Player'
class Media(dbus.service.Object):
    def __init__(s,name,app,title,artist,playing,art=None):
        s.link=dbus.SessionBus(private=True); s.name=name
        s.owned=dbus.service.BusName(MP+'.'+name,s.link)
        data={'xesam:title':title,'xesam:artist':dbus.Array([artist],signature='s'),'mpris:length':dbus.Int64(248000000)}
        if art: data['mpris:artUrl']=art
        s.values={MP:{'Identity':app},PL:{'PlaybackStatus':'Playing' if playing else 'Paused','Position':dbus.Int64(62000000),
            'Metadata':dbus.Dictionary(data,signature='sv'),'CanPlay':True,'CanPause':True,'CanGoNext':True,'CanGoPrevious':False}}
        super().__init__(s.link,'/org/mpris/MediaPlayer2')
    @dbus.service.method(PR,in_signature='s',out_signature='a{sv}')
    def GetAll(s,i): return dbus.Dictionary(s.values[i],signature='sv')
    @dbus.service.method(PL)
    def PlayPause(s):
        log('PlayPause',s.name)
        now=s.values[PL]['PlaybackStatus']; s.values[PL]['PlaybackStatus']='Paused' if now=='Playing' else 'Playing'
    @dbus.service.method(PL)
    def Next(s): log('Next',s.name)
    @dbus.service.method(PL)
    def Previous(s): log('Previous',s.name)
if not os.path.exists(os.environ['T']+'/no-players'):
    players=[Media('alpha','Alpha Player','A quiet morning','Example Band',False),
        Media('beta','Beta Player','A song with a rather long title that has to be cut','Another Example',True,'file://'+cover)]
