#!/usr/bin/python3 -I
# A made-up login service: takes the brightness and the power button, and
# writes down both.
import os, sys
import dbus, dbus.bus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

LOGIN = 'org.freedesktop.login1'
DBusGMainLoop(set_as_default=True)
bus = dbus.bus.BusConnection(os.environ['DBUS_SYSTEM_BUS_ADDRESS'])
log = lambda *words: print(*words, file=open(sys.argv[1], 'a'), flush=True)

class Manager(dbus.service.Object):
    @dbus.service.method(LOGIN + '.Manager', 'ssss', 'h')
    def Inhibit(self, what, who, why, mode):
        log('Inhibit', what, mode)
        end, self.held = os.pipe()
        return dbus.types.UnixFd(end)

class Session(dbus.service.Object):
    @dbus.service.method(LOGIN + '.Session', 'ssu')
    def SetBrightness(self, kind, name, value):
        log('SetBrightness', kind, name, int(value))
        with open(f"{os.environ['SHELLWIZ_HW_ROOT']}/sys/class/{kind}/{name}/brightness", 'w') as file:
            file.write(f'{value}\n')

name = dbus.service.BusName(LOGIN, bus)
manager = Manager(bus, '/org/freedesktop/login1')
session = Session(bus, '/org/freedesktop/login1/session/auto')
log('ready')
GLib.MainLoop().run()
