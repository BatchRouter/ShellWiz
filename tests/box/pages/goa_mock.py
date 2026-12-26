#!/usr/bin/python3 -I
"""A made-up service for online accounts on the session bus. Logs every change
to argv[1]. "Signing in" is a file at argv[2]: when it is there, one more
account comes."""
import os, sys, dbus, dbus.service, dbus.mainloop.glib
from gi.repository import GLib
log = lambda *a: print(*a, file=open(sys.argv[1], 'a'), flush=True)
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
NAME = 'org.gnome.OnlineAccounts'
ROOT = '/org/gnome/OnlineAccounts'
ACCOUNT = NAME + '.Account'
PROPERTIES = 'org.freedesktop.DBus.Properties'
OBJECTS = 'org.freedesktop.DBus.ObjectManager'
USES = ('Mail', 'Calendar', 'Contacts', 'Files')
class Root(dbus.service.Object):
    @dbus.service.method(OBJECTS, out_signature='a{oa{sa{sv}}}')
    def GetManagedObjects(self):
        return {dbus.ObjectPath(a.path): a.parts() for a in accounts.values()}
    @dbus.service.signal(OBJECTS, signature='oa{sa{sv}}')
    def InterfacesAdded(self, path, parts): pass
    @dbus.service.signal(OBJECTS, signature='oas')
    def InterfacesRemoved(self, path, parts): pass
class Account(dbus.service.Object):
    def __init__(self, uid, provider, identity, uses, signed_out=False, locked=False):
        self.path = f'{ROOT}/Accounts/{uid}'
        self.uses = uses
        self.about = {'ProviderName': provider, 'PresentationIdentity': identity,
                      'AttentionNeeded': signed_out, 'IsLocked': locked}
        accounts[uid] = self
        super().__init__(bus, self.path)
    def parts(self):
        about = dict(self.about)
        for use in USES:
            about[use + 'Disabled'] = self.uses.get(use) is False
        parts = {ACCOUNT: dbus.Dictionary(about, signature='sv')}
        for use, on in self.uses.items():
            if on: parts[f'{NAME}.{use}'] = dbus.Dictionary({}, signature='sv')
        return dbus.Dictionary(parts, signature='sa{sv}')
    @dbus.service.method(PROPERTIES, in_signature='ssv')
    def Set(self, interface, name, value):
        log('Set', self.about['ProviderName'], name, bool(value))
        if self.about['ProviderName'] == 'Microsoft': raise dbus.DBusException('refused')
        self.uses[name.removesuffix('Disabled')] = not value
        self.PropertiesChanged(interface, {name: value}, [])
    @dbus.service.signal(PROPERTIES, signature='sa{sv}as')
    def PropertiesChanged(self, interface, changed, gone): pass
    @dbus.service.method(ACCOUNT)
    def Remove(self):
        log('Remove', self.about['ProviderName'])
        accounts.pop(self.path.rsplit('/', 1)[1])
        root.InterfacesRemoved(self.path, [ACCOUNT])
        self.remove_from_connection()
accounts = {}
root = Root(bus, ROOT)
Account('one', 'Google', 'kim@example.org', {'Mail': True, 'Calendar': True, 'Contacts': False, 'Files': True})
Account('two', 'Nextcloud', 'kim@cloud.example.net', {'Calendar': True, 'Contacts': True, 'Files': True}, signed_out=True)
Account('three', 'Microsoft', 'kim@example.com', {'Files': True})
Account('four', 'IMAP and SMTP', 'office@example.com', {'Mail': True}, locked=True)
def signed_in():
    if not os.path.exists(sys.argv[2]) or 'five' in accounts: return True
    new = Account('five', 'WebDAV', 'files.example.net', {'Files': True})
    root.InterfacesAdded(new.path, new.parts())
    return True
GLib.timeout_add(200, signed_in)
name = dbus.service.BusName(NAME, bus)
log('ready')
GLib.MainLoop().run()
