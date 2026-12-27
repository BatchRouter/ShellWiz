W='org.freedesktop.UPower'; V=W+'.Device'; u=dbus.UInt32
def bat(**k):
    d={'Type':u(2),'IsPresent':True,'Percentage':63.0,'State':u(2),'TimeToEmpty':dbus.Int64(5460),'TimeToFull':dbus.Int64(0),'Capacity':79.6,'ChargeCycles':dbus.Int32(162),'Model':'X'}; d.update(k); return {V:d}
all_={'BAT0':bat(),'BAT1':bat(Percentage=100.0,State=u(5),Capacity=70.4,ChargeCycles=dbus.Int32(263)),'AC':bat(Type=u(1)),'mouse':bat(Type=u(5),Percentage=12.0,State=u(0),Model='MX Master 3')}
class Power(Obj):
    @dbus.service.method(W,out_signature='ao')
    def EnumerateDevices(s): return [dbus.ObjectPath('/org/freedesktop/UPower/devices/'+k) for k in all_]
n1=dbus.service.BusName(W,bus); Power('/org/freedesktop/UPower',{}); [Obj('/org/freedesktop/UPower/devices/'+k,v) for k,v in all_.items()]
