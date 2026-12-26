#!/usr/bin/python3 -I
"""A made-up calendar service on the session bus, with events around today.
Logs every call to argv[1]. Nothing of it can change anything."""
import datetime, sys, dbus, dbus.service, dbus.mainloop.glib
from gi.repository import GLib
log = lambda *a: print(*a, file=open(sys.argv[1], 'a'), flush=True)
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
names = [dbus.service.BusName('org.gnome.evolution.dataserver.' + n, bus) for n in ('Sources5', 'Calendar8')]
today = datetime.date.today()
now = datetime.datetime.now()
day = lambda n: (today + datetime.timedelta(days=n)).strftime('%Y%m%d')
at = lambda minutes: (now + datetime.timedelta(minutes=minutes)).strftime('%Y%m%dT%H%M00')
def event(uid, title, *lines):
    return '\r\n'.join(['BEGIN:VEVENT', 'UID:' + uid, 'SUMMARY:' + title, *lines, 'END:VEVENT'])
calendars = {
    'work': ('#62a0ea', 'true', [
        event('1', 'Standup', f'DTSTART:{day(-14)}T091500', 'DURATION:PT15M', 'RRULE:FREQ=WEEKLY'),
        event('2', 'Planning for the next quarter with a very long title that cannot fit',
              f'DTSTART:{at(8)}', 'DURATION:PT1H'),
        event('3', 'Review', f'DTSTART:{day(2)}T140000', f'DTEND:{day(2)}T150000'),
    ]),
    'home': ('#57e389', 'true', [
        event('4', 'Holiday', f'DTSTART;VALUE=DATE:{day(0)}'),
        event('5', 'Dentist', f'DTSTART:{at(-90)}', 'DURATION:PT30M'),
    ]),
    'hidden': ('#e01b24', 'false', [event('6', 'NOT SHOWN', f'DTSTART:{at(30)}')]),
}
if 'empty' in sys.argv[2:]:
    calendars = {uid: (color, selected, []) for uid, (color, selected, _) in calendars.items()}
class Sources(dbus.service.Object):
    @dbus.service.method('org.freedesktop.DBus.ObjectManager', out_signature='a{oa{sa{sv}}}')
    def GetManagedObjects(self):
        log('GetManagedObjects')
        found = {}
        for uid, (color, selected, _) in calendars.items():
            data = f'[Data Source]\nDisplayName={uid}\nEnabled=true\n\n[Calendar]\nBackendName=local\nColor={color}\nSelected={selected}\n'
            found[dbus.ObjectPath('/org/gnome/evolution/dataserver/SourceManager/' + uid)] = {
                'org.gnome.evolution.dataserver.Source': {'UID': uid, 'Data': data}}
        return found
class Factory(dbus.service.Object):
    @dbus.service.method('org.gnome.evolution.dataserver.CalendarFactory', in_signature='s', out_signature='ss')
    def OpenCalendar(self, uid):
        log('OpenCalendar', uid)
        return '/calendar/' + uid, 'org.gnome.evolution.dataserver.Calendar8'
class Calendar(dbus.service.Object):
    def __init__(self, uid):
        self.uid = uid
        super().__init__(bus, '/calendar/' + uid)
    @dbus.service.method('org.gnome.evolution.dataserver.Calendar', out_signature='as')
    def Open(self):
        return []
    @dbus.service.method('org.gnome.evolution.dataserver.Calendar', in_signature='s', out_signature='as')
    def GetObjectList(self, query):
        log('GetObjectList', self.uid, query)
        return calendars[self.uid][2]
    @dbus.service.method('org.gnome.evolution.dataserver.Calendar')
    def Close(self):
        log('Close', self.uid)
kept = [Sources(bus, '/org/gnome/evolution/dataserver/SourceManager'),
        Factory(bus, '/org/gnome/evolution/dataserver/CalendarFactory'), *map(Calendar, calendars)]
log('ready')
GLib.MainLoop().run()
