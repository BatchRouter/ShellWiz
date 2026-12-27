# What the locked screen says about music and notifications, in our own window
# manager with a made-up player and made-up apps: first as text over the
# socket, then on the screen, where the button of the player is clicked.
size
windows=$S/../../window-manager/target/debug/wiz-windows
export PATH=$S/../../target/loginwiz/target/debug:$PATH
place=$XDG_RUNTIME_DIR/loginwiz/news
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz"
# Programs of this computer that start with a desktop have no place here.
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
is() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
chosen() { echo "{\"appearance\": {\"own_lock\": true, \"lock_notes\": \"$1\", \"lock_song\": $2}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; }
cat >"$T/send.py" <<'P'
import dbus, sys
service = dbus.Interface(dbus.SessionBus().get_object('org.freedesktop.Notifications', '/org/freedesktop/Notifications'), 'org.freedesktop.Notifications')
for title in sys.argv[2:]:
    service.Notify(sys.argv[1], 0, '', title, 'Lunch at twelve?', [], {}, 5000)
P
# Listens like the lock screen does, has messages sent meanwhile, and prints
# the last state on one line.
cat >"$T/listen.py" <<'P'
import os, socket, subprocess, sys, time
link = socket.socket(socket.AF_UNIX); link.settimeout(.2); link.connect(sys.argv[1])
time.sleep(.5)
subprocess.run(['python3', os.environ['T'] + '/send.py', 'Chat', 'Ada', 'Bob'], check=True)
said, end = b'', time.time() + 3
while time.time() < end:
    try: said += link.recv(9999)
    except socket.timeout: pass
print(said.decode().split('end\n')[-2].replace('\t', '|').replace('\n', ' '))
P
listen() { python3 "$T/listen.py" "$place"; }
chosen Apps true
env LD_LIBRARY_PATH="${LABWC_ROOT:+$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu}" "$windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH XDG_CURRENT_DESKTOP=Wiz:GNOME "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 150); do [ -S "$place" ] && break; sleep .1; done
WIZ_WINDOWS=$(sed -n "s/^WIZ_WINDOWS=//p" "$T/windows.log")
export WIZ_WINDOWS
is "$(stat -c %a "${place%/*}")" 700 "only this person can listen"
python3 -I "$T/app_made_up.py" tune 0 player >"$T/tune.log" &
"$XT" sleep 1.5
python3 "$T/send.py" Early "Before the lock"
is "$(listen)" "song|pbta|A made-up song| note|2|Chat| " "the app is named, and what came earlier is not"
chosen Text false; "$XT" sleep 2
is "$(listen)" "note|2|Chat|Bob: Lunch at twelve? " "with text, and without the song"
chosen Nothing false; "$XT" sleep 2
is "$(listen)" "" "nothing at all"
chosen Text true; "$XT" sleep 2
WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log") "$BIN" --settings lock
"$XT" sleep 2 shot "$T/news-0-settings.png"
python3 -I "$S/desk.py" ask '{"do":"lock"}' >/dev/null
python3 -I "$S/desk.py" locked true && echo "OK: the screen is locked" || echo "NOT OK: the screen is locked"
"$XT" sleep 1.5
python3 "$T/send.py" Chat Ada
python3 "$T/send.py" Mail "A letter" "One more"
"$XT" sleep 2 shot "$T/news-1-locked.png"
"$XT" focus
"$XT" click ${PAUSE:-845 798} sleep 2 shot "$T/news-2-paused.png"
is "$(cat "$T/tune.log")" "player: PlayPause" "the button stops the player"
# Back, play, forward: the third stop of the Tab key. Letters go to the field.
"$XT" key Tab key Tab key Tab key space sleep 1.5 shot "$T/news-3-next.png"
is "$(tail -n 1 "$T/tune.log")" "player: Next" "the keyboard reaches the buttons"
"$XT" type abc sleep .5 shot "$T/news-4-typed.png"
is "$(wc -l <"$T/tune.log")" 2 "typing presses no button"
python3 -I "$S/desk.py" locked true && echo "OK: it is still locked" || echo "NOT OK: it is still locked"
jobs -p | xargs -r kill 2>/dev/null
grep -i "panic" "$T/windows.log"
