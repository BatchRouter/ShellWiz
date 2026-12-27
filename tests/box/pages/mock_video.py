# A made-up battery and power mode, run by mock_base.py. The case changes them
# by writing "battery" or "power-saver" into $T/power.
names=[dbus.service.BusName(n,bus) for n in ('org.freedesktop.UPower','org.freedesktop.UPower.PowerProfiles')]
UP='org.freedesktop.UPower'; DEV=UP+'.Device'; PP=UP+'.PowerProfiles'
battery=Obj('/org/freedesktop/UPower/devices/DisplayDevice',
    {DEV:{'Type':dbus.UInt32(2),'IsPresent':True,'Percentage':dbus.Double(64),'State':dbus.UInt32(1)}})
profiles=Obj('/org/freedesktop/UPower/PowerProfiles',{PP:{'ActiveProfile':'balanced','Profiles':dbus.Array(
    [dbus.Dictionary({'Profile':n},signature='sv') for n in ('power-saver','balanced')],signature='a{sv}')}})
def look():
    try: said=open(os.environ['T']+'/power').read()
    except OSError: said=''
    battery.props[DEV]['State']=dbus.UInt32(2 if 'battery' in said else 1)
    profiles.props[PP]['ActiveProfile']='power-saver' if 'power-saver' in said else 'balanced'
    return True
GLib.timeout_add(200,look)
