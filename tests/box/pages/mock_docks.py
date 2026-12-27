# Made-up bolt, run by mock_base.py on the box's private bus.
B='org.freedesktop.bolt'
MAN,DEV=B+'1.Manager',B+'1.Device'
ROOT='/org/freedesktop/bolt'
def path(p): return dbus.ObjectPath(p)
class Device(Obj):
    @dbus.service.method(DEV,in_signature='s')
    def Authorize(s,flags):
        log('Authorize',s.props[DEV]['Name'])
        if s.props[DEV]['Name']=='Card reader': raise Denied('Refused')
        s.put(DEV,'Status','authorized')
devices={}
def device(uid,name,status,stored=False,policy='default',kind='peripheral'):
    p=ROOT+'/devices/'+uid
    devices[uid]=Device(p,{DEV:{'Uid':uid,'Name':name,'Vendor':'Acme','Type':kind,'Status':status,'Stored':stored,'Policy':policy,'Label':''}})
device('host','Laptop','authorized',kind='host')
device('dock','Desk dock','connected')
device('card','Card reader','connected')
device('old','Travel dock','disconnected',True,'auto')
class Manager(Obj):
    @dbus.service.method(MAN,out_signature='ao')
    def ListDevices(s): return dbus.Array([path(d.p) for d in devices.values()],signature='o')
    @dbus.service.method(MAN,in_signature='sss',out_signature='o')
    def EnrollDevice(s,uid,policy,flags):
        log('EnrollDevice',uid,policy); d=devices[uid]
        d.put(DEV,'Stored',True); d.put(DEV,'Policy',policy); d.put(DEV,'Status','authorized'); return path(d.p)
    @dbus.service.method(MAN,in_signature='s')
    def ForgetDevice(s,uid):
        log('ForgetDevice',uid); d=devices[uid]
        d.put(DEV,'Stored',False); d.put(DEV,'Policy','default')
        if d.props[DEV]['Status']=='disconnected': devices.pop(uid); d.remove_from_connection()
n1=dbus.service.BusName(B,bus); Manager(ROOT,{MAN:{'SecurityLevel':'user'}})
