# Notifications from three made-up apps: pop-ups, the list by app, a reply from
# the list, and an app that has left.
window_manager
picture() { "$XT" still shot "$T/notices-$1.png"; }
cat >"$T/sender.py" <<'PY'
import dbus, dbus.mainloop.glib, sys, gi
from gi.repository import GLib
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
service = dbus.Interface(bus.get_object('org.freedesktop.Notifications', '/org/freedesktop/Notifications'), 'org.freedesktop.Notifications')
app, stay, messages = sys.argv[1], sys.argv[2] == 'stay', sys.argv[3:]
actions = ['default', 'Open', 'inline-reply', 'Reply', 'mute', 'Mute'] if app == 'Chat' else ['open', 'Show it']
for message in messages:
    service.Notify(app, 0, 'mail-unread', message, 'A message with <b>some</b> text &amp; more.', actions, {}, 0 if app == 'Chat' else 5000)
for name in ('ActionInvoked', 'NotificationReplied', 'NotificationClosed'):
    bus.add_signal_receiver(lambda *a, n=name: print(app, n, *a, flush=True), name)
try:
    service.CloseNotification(dbus.UInt32(9999))
except dbus.DBusException as error:
    print('unknown one:', error.get_dbus_name(), repr(error.get_dbus_message()), flush=True)
if stay: GLib.MainLoop().run()
PY
desktop
python3 "$T/sender.py" Mail gone "New letter"
python3 "$T/sender.py" Files stay "Copy finished" &
"$XT" sleep .7
python3 "$T/sender.py" Chat stay "Lunch at noon?" "Who brings the cake?" "See you there" &
"$XT" sleep 1; picture 1-pop-ups
"$XT" click 1407 876 sleep 1; picture 2-list
"$XT" click ${REPLY_AT:-1200 582} sleep .3 type "Me" sleep .3; picture 3-reply-typed
"$XT" key Return sleep .8; picture 4-reply-sent
jobs -p | xargs -r kill 2>/dev/null
grep -i panic "$T/shell.log"
