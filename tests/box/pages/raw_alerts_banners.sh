# Pop-ups: they slide in and stack, more than fit go into one line, one rests
# under the pointer, a short drag comes back and a long one throws it away.
window_manager
picture() { "$XT" still shot "$T/alerts_banners-$1.png"; }
cat >"$T/send.py" <<'PY'
import dbus, sys
service = dbus.Interface(dbus.SessionBus().get_object('org.freedesktop.Notifications', '/org/freedesktop/Notifications'), 'org.freedesktop.Notifications')
for number in sys.argv[2:]:
    service.Notify('Mail', 0, 'mail-unread', 'Letter ' + number, 'A short message about the day.', ['open', 'Show it'], {}, int(sys.argv[1]))
PY
send() { python3 "$T/send.py" "$@"; }
film() { python3 -I "$S/film.py" "$T/alerts_banners-$1.png" 1.2 1068 500 372 352; }
desktop
send 0 1
"$XT" sleep .5; picture 0-one
send 0 2 & film 1-slide
wait $!
send 0 3 4 5 6 7 8
"$XT" sleep .5; picture 2-many
# Short drag: comes back.
"$XT" move 1150 800 press sleep .2 move 1200 800 sleep .2 move 1220 800 sleep .4 shot "$T/alerts_banners-3-dragged.png"
"$XT" release sleep .5; picture 4-back
# Long drag: gone.
"$XT" move 1150 800 press sleep .2 move 1250 800 sleep .2 move 1380 800 sleep .3 release sleep .7; picture 5-swiped
# The line opens the list.
"$XT" click 1258 254 sleep .8; picture 6-center
"$XT" key Escape sleep .5
# One rests under the pointer while the others leave.
send 3000 9
"$XT" move 1150 800 sleep 5; "$XT" still shot "$T/alerts_banners-7-held.png"
"$XT" move 600 300 sleep 5; picture 8-left
# Without animations everything is in its place at once.
gsettings set org.cinnamon.desktop.interface enable-animations false; "$XT" sleep 1
send 0 10 & film 9-still
wait $!
picture 10-still
grep -i panic "$T/shell.log"
