#!/usr/bin/python3 -I
"""A screen saver on the session bus that says the screen is locked."""
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
DBusGMainLoop(set_as_default=True)
NAME = 'org.gnome.ScreenSaver'
bus = dbus.SessionBus()
name = dbus.service.BusName(NAME, bus)
class Saver(dbus.service.Object):
    @dbus.service.method(NAME, out_signature='b')
    def GetActive(self):
        return True
saver = Saver(bus, '/org/gnome/ScreenSaver')
GLib.MainLoop().run()
