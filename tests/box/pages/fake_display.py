#!/usr/bin/python3 -I
"""Pretend display and brightness services on the box's private session bus.
argv: calls file, scenario (two|refuse|none). With none only brightness exists."""
import os, sys, dbus, dbus.service, dbus.mainloop.glib
from gi.repository import GLib
calls, scenario = sys.argv[1], sys.argv[2]
log = lambda *a: print(*a, file=open(calls, 'a'), flush=True)
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
D = 'org.cinnamon.Muffin.DisplayConfig'
P = 'org.cinnamon.SettingsDaemon.Power'
ids = [('eDP-1', 'AAA', 'Panel', '0x1'), ('HDMI-1', 'BBB', 'Desk', '0x2')]

def props(d): return dbus.Dictionary(d, signature='sv')
def mode(w, h, r, scales, *flags):
    return ('%dx%d@%s' % (w, h, r), w, h, float(r), 1.0, dbus.Array(scales, signature='d'), {f: True for f in flags})

MODES = [
    [mode(1920, 1080, 60, [1.0, 1.25, 2.0], 'is-preferred'), mode(1920, 1080, 48, [1.0, 1.25, 2.0]), mode(1280, 720, 60, [1.0])],
    [mode(2560, 1440, 75, [1.0, 1.25, 2.0], 'is-preferred'), mode(1920, 1080, 60, [1.0, 1.25, 2.0]), mode(1280, 720, 60, [1.0])],
]
NAMES = ['Built-in display', 'Desk screen 27"']
serial = 1
# x, y, scale, transform, primary, [(connector, mode)]
logical = [(0, 0, 1.0, 0, True, [('eDP-1', '1920x1080@60')]), (1920, 0, 1.0, 0, False, [('HDMI-1', '2560x1440@75')])]

class Displays(dbus.service.Object):
    @dbus.service.method(D, out_signature='ua((ssss)a(siiddada{sv})a{sv})a(iiduba(ssss)a{sv})a{sv}')
    def GetCurrentState(self):
        current = {c: m for g in logical for c, m in g[5]}
        monitors = []
        for i, ident in enumerate(ids):
            modes = []
            for m in MODES[i]:
                f = dict(m[6])
                if current.get(ident[0]) == m[0]: f['is-current'] = True
                modes.append(m[:6] + (props(f),))
            extra = {'display-name': NAMES[i], 'is-builtin': i == 0}
            if i == 1: extra['is-underscanning'] = False
            monitors.append((ident, modes, props(extra)))
        groups = [(x, y, s, dbus.UInt32(t), p, [next(i for i in ids if i[0] == c) for c, _ in outs], props({}))
                  for x, y, s, t, p, outs in logical]
        return (dbus.UInt32(serial), monitors, groups,
                props({'layout-mode': dbus.UInt32(2), 'global-scale-required': True}))

    @dbus.service.method(D, in_signature='uua(iiduba(ssa{sv}))a{sv}')
    def ApplyMonitorsConfig(self, used, method, groups, properties):
        global serial, logical
        new = [(int(x), int(y), float(s), int(t), bool(p), [(str(c), str(m)) for c, m, _ in outs])
               for x, y, s, t, p, outs in groups]
        log('Apply method=%d serial=%s' % (method, 'ok' if used == serial else 'old'),
            ' | '.join('%d,%d x%g t%d%s %s' % (x, y, s, t, ' main' if p else '', '+'.join(c + ':' + m for c, m in o))
                       for x, y, s, t, p, o in new),
            *['%s=%s' % (k, int(v)) for _, _, _, _, _, o in groups for _, _, vs in o for k, v in vs.items()])
        if used != serial:
            raise dbus.DBusException('The requested configuration is based on stale information',
                                     name='org.freedesktop.DBus.Error.AccessDenied')
        if scenario == 'refuse':
            raise dbus.DBusException('Logical monitors not adjacent', name='org.freedesktop.DBus.Error.InvalidArgs')
        logical = new; serial += 1; self.MonitorsChanged()

    @dbus.service.signal(D)
    def MonitorsChanged(self): pass

light = {'Screen': 70, 'Keyboard': 50}

# Two interfaces share the method names, so messages are answered by hand.
class Power(dbus.service.FallbackObject):
    pass

def power(connection, message):
    if message.get_path() != '/org/cinnamon/SettingsDaemon/Power': return dbus.lowlevel.HANDLER_RESULT_NOT_YET_HANDLED
    part, name = message.get_interface().rsplit('.', 1)[-1], message.get_member()
    if part not in light: return dbus.lowlevel.HANDLER_RESULT_NOT_YET_HANDLED
    if name == 'SetPercentage':
        light[part] = int(message.get_args_list()[0]); log('SetPercentage', part, light[part])
    reply = dbus.lowlevel.MethodReturnMessage(message)
    reply.append(dbus.UInt32(light[part]), signature='u')
    connection.send_message(reply)
    return dbus.lowlevel.HANDLER_RESULT_HANDLED

held = []
if scenario != 'none':
    held.append(dbus.service.BusName('test.DisplayConfig', bus))
    Displays(bus, '/org/cinnamon/Muffin/DisplayConfig')
held.append(dbus.service.BusName(P, bus))
bus.add_message_filter(power)
def plug():
    global serial
    if os.path.exists(calls + '.plug') and len(ids) == 2:
        ids.append(('DP-1', 'CCC', 'Third', '0x3')); MODES.append(MODES[1]); NAMES.append('Projector'); serial += 1
    return True
GLib.timeout_add(300, plug)
log('fake ready'); GLib.MainLoop().run()
