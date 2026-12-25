#!/usr/bin/python3 -I
"""A made-up login service: writes down who makes the computer wait before it
sleeps, and says on request that it is about to sleep, awake, or to be locked.
Requests are the lines it reads, and what happens is written line by line."""
import os
import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
OWN = "/org/freedesktop/login1/session/_31"
MANAGER = "org.freedesktop.login1.Manager"


def say(text):
    print(text, flush=True)


class Session(dbus.service.Object):
    @dbus.service.signal("org.freedesktop.login1.Session")
    def Lock(self):
        pass


class Manager(dbus.service.Object):
    @dbus.service.method(MANAGER, in_signature="ssss", out_signature="h")
    def Inhibit(self, what, who, why, mode):
        ours, theirs = os.pipe()
        say(f"waits: {what} {mode}")
        GLib.io_add_watch(ours, GLib.IO_HUP, lambda *_: (say("may sleep"), os.close(ours))[1])
        fd = dbus.types.UnixFd(theirs)
        os.close(theirs)
        return fd

    @dbus.service.method(MANAGER, in_signature="u", out_signature="o")
    def GetSessionByPID(self, pid):
        return dbus.ObjectPath(OWN)

    @dbus.service.signal(MANAGER, signature="b")
    def PrepareForSleep(self, start):
        pass


bus = dbus.SystemBus()
name = dbus.service.BusName("org.freedesktop.login1", bus)
manager = Manager(bus, "/org/freedesktop/login1")
session = Session(bus, OWN)


def asked(source, _):
    line = os.read(source, 100).decode()
    for word in line.split():
        {"sleep": lambda: manager.PrepareForSleep(True),
         "awake": lambda: manager.PrepareForSleep(False),
         "lock": session.Lock}[word]()
    return True


GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN, asked)
say("ready")
GLib.MainLoop().run()
