# Pop-ups and the arrow of the tray with the taskbar at the top and the sides.
window_manager
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
cat >"$T/send.py" <<'PY'
import dbus, sys
service = dbus.Interface(dbus.SessionBus().get_object('org.freedesktop.Notifications', '/org/freedesktop/Notifications'), 'org.freedesktop.Notifications')
for number in sys.argv[2:]:
    service.Notify('Mail', 0, 'mail-unread', 'Letter ' + number, 'A short message about the day.', ['open', 'Show it'], {}, int(sys.argv[1]))
PY
send() { python3 "$T/send.py" "$@"; }
for edge in Top Left Right; do
    echo "{\"appearance\": {\"bar_position\": \"$edge\", \"animations\": false}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
    case $edge in Top) arrow="1198 23" ;; Left) arrow="27 692" ;; Right) arrow="1413 692" ;; esac
    desktop; app=$!
    send 0 1 2; "$XT" sleep 1.5 shot "$T/$PAGE-${edge,,}-1-popups.png"
    # A click on the desktop must still reach it under the pop-ups' window.
    "$XT" click $arrow sleep 1.2 shot "$T/$PAGE-${edge,,}-2-overflow.png"
    kill $app; wait $app 2>/dev/null; sleep .5
done
grep -i panic "$T/shell.log"
