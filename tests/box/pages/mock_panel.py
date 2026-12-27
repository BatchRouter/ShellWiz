#!/usr/bin/python3 -I
"""A pretend Cinnamon on the session bus. Writes "hide" or "return" into argv[1]
for each thing it is asked to do with its panels."""
import sys, time, dbus, dbus.service, dbus.mainloop.glib
from gi.repository import GLib
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName('org.Cinnamon', bus)


class Cinnamon(dbus.service.Object):
    @dbus.service.method('org.Cinnamon', in_signature='s', out_signature='bs')
    def Eval(self, code):
        asked = 'hide' if 'panel.disable' in code else 'return'
        print(f'{time.time():.1f} {asked}', file=open(sys.argv[1], 'a'), flush=True)
        return True, ''


it = Cinnamon(bus, '/org/Cinnamon')
GLib.MainLoop().run()
