import dbus,dbus.service,sys
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
DBusGMainLoop(set_as_default=True); N='org.freedesktop.Notifications'; b=dbus.SessionBus(); name=dbus.service.BusName(N,b)
class O(dbus.service.Object):
    @dbus.service.method(N,in_signature='susssasa{sv}i',out_signature='u')
    def Notify(self,app,r,icon,title,body,a,h,t): open(sys.argv[1],'a').write(f'Notify {app}: {title}\n'); return 1
    @dbus.service.method(N,out_signature='as')
    def GetCapabilities(self): return ['body']
o=O(b,'/org/freedesktop/Notifications'); GLib.MainLoop().run()
