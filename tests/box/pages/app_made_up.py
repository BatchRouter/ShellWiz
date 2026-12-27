# A made-up app: windows of its own, reports on its icon and, if asked, a music
# player. What it says is read from files next to it, so a case can change it.
#   app_made_up.py <name> <windows> [report] [player] [tray=<color>]
import ctypes as C, os, sys
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

name, windows, what = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
T = os.environ['T']
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()

X = C.CDLL('libX11.so.6')
X.XOpenDisplay.restype = C.c_void_p
X.XDefaultRootWindow.restype = X.XCreateSimpleWindow.restype = C.c_ulong
class Hint(C.Structure): _fields_ = [('name', C.c_char_p), ('kind', C.c_char_p)]
d = C.c_void_p(X.XOpenDisplay(None)); root = C.c_ulong(X.XDefaultRootWindow(d))
for n in range(windows):
    w = C.c_ulong(X.XCreateSimpleWindow(d, root, 120 * n + 80, 60 * n + 80, 320, 220, 0, C.c_ulong(0), C.c_ulong(0x334455)))
    X.XSetClassHint(d, w, C.byref(Hint(name.encode(), name.title().encode())))
    X.XStoreName(d, w, b'%s %d' % (name.title().encode(), n + 1))
    X.XMapWindow(d, w)
X.XFlush(d)

class Reports(dbus.service.Object):
    @dbus.service.signal('com.canonical.Unity.LauncherEntry', signature='sa{sv}')
    def Update(self, app, values): pass

said = None
reports = Reports(bus, '/com/canonical/unity/launcherentry/1')
def report():
    global said
    try: now = open(f'{T}/{name}.report').read().split()
    except OSError: return True
    if now != said:
        said = now
        values = {}
        for word in now:
            key, value = word.split('=')
            kinds = {'count': dbus.Int64, 'progress': dbus.Double}
            values[key] = kinds[key](value) if key in kinds else dbus.Boolean(value == '1')
        reports.Update(f'application://{name}.desktop', dbus.Dictionary(values, signature='sv'))
    return True

class Player(dbus.service.Object):
    playing = True
    def values(self, interface):
        if interface == 'org.mpris.MediaPlayer2':
            return {'Identity': name.title(), 'DesktopEntry': name}
        try: next_ = open(f'{T}/{name}.player').read().strip() != 'last'
        except OSError: next_ = True
        return {'PlaybackStatus': 'Playing' if self.playing else 'Paused',
                'CanGoNext': next_, 'CanGoPrevious': True, 'CanPlay': True, 'CanPause': True,
                'Metadata': dbus.Dictionary({'xesam:title': 'A made-up song'}, signature='sv')}
    @dbus.service.method('org.freedesktop.DBus.Properties', 'ss', 'v')
    def Get(self, interface, key): return self.values(interface)[key]
    @dbus.service.method('org.freedesktop.DBus.Properties', 's', 'a{sv}')
    def GetAll(self, interface): return self.values(interface)
    def pressed(self, what):
        print('player:', what, flush=True)
    @dbus.service.method('org.mpris.MediaPlayer2.Player')
    def PlayPause(self):
        self.playing = not self.playing; self.pressed('PlayPause')
    @dbus.service.method('org.mpris.MediaPlayer2.Player')
    def Next(self): self.pressed('Next')
    @dbus.service.method('org.mpris.MediaPlayer2.Player')
    def Previous(self): self.pressed('Previous')

class Tray(dbus.service.Object):
    def __init__(self, color):
        super().__init__(bus, '/StatusNotifierItem')
        dot = bytes([255, *bytes.fromhex(color)])
        clear = bytes(4)
        art = b''.join(dot if (x - 23) ** 2 + (y - 23) ** 2 < 400 else clear
                       for y in range(46) for x in range(46))
        self.values = {'Id': name, 'Title': name.title(), 'Status': 'Active', 'IconPixmap':
                       dbus.Array([dbus.Struct((dbus.Int32(46), dbus.Int32(46), dbus.ByteArray(art)))],
                                  signature='(iiay)')}
    @dbus.service.method('org.freedesktop.DBus.Properties', 'ss', 'v')
    def Get(self, interface, key): return self.values[key]
    @dbus.service.method('org.freedesktop.DBus.Properties', 's', 'a{sv}')
    def GetAll(self, interface): return self.values
    @dbus.service.method('org.kde.StatusNotifierItem', 'ii')
    def Activate(self, x, y): print('tray:', name, 'activate', flush=True)
    @dbus.service.method('org.kde.StatusNotifierItem', 'ii')
    def ContextMenu(self, x, y): print('tray:', name, 'menu', flush=True)

for word in what:
    if word.startswith('tray='):
        item = Tray(word[5:])
        # Real apps register again with a tray that starts later.
        def register(owner):
            if owner:
                bus.call_async(owner, '/StatusNotifierWatcher', 'org.kde.StatusNotifierWatcher',
                               'RegisterStatusNotifierItem', 's', ('/StatusNotifierItem',),
                               lambda *_: None, lambda *_: None)
        watching = bus.watch_name_owner('org.kde.StatusNotifierWatcher', register)
if 'player' in what:
    owned = dbus.service.BusName(f'org.mpris.MediaPlayer2.{name}', bus)
    Player(bus, '/org/mpris/MediaPlayer2')
if 'report' in what:
    GLib.timeout_add(100, report)
GLib.timeout_add_seconds(180, sys.exit)
GLib.MainLoop().run()
