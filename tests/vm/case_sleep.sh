# The computer waits with going to sleep until the screen is locked, and the
# login service can have it locked. That service is made up, because a small
# computer in a test never sleeps.
source "$root/tests/vm/person.sh"
export DBUS_SYSTEM_BUS_ADDRESS
DBUS_SYSTEM_BUS_ADDRESS=$(dbus-daemon --config-file="$root/tests/box/bus.conf" --print-address --fork)
mkfifo /tmp/login
python3 -I "$root/tests/vm/login_service.py" <>/tmp/login >"$T/login.txt" 2>&1 &
tell() { echo "$1" >/tmp/login; }
# heard TEXT COUNT WHAT: the service wrote this line so many times by now.
heard() {
    for _ in $(seq 100); do [ "$(grep -c "$1" "$T/login.txt")" = "$2" ] && break; sleep .2; done
    [ "$(grep -c "$1" "$T/login.txt")" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3"
}
heard ready 1 "the login service runs"
begin
tell sleep
sleep 2
check "nothing is locked before the person wants it" false
heard waits 0 "and the computer waits for nobody"
desk ask '{"do":"locking","on":true,"sleep":true}'
heard "waits: sleep delay" 1 "the computer waits for the lock screen"
ready app
sleep 1
tell sleep
heard "may sleep" 1 "it may sleep"
check "the screen is locked by then" true
ready locked
# Time for the picture.
sleep 6
tell awake
heard "waits: sleep delay" 2 "it waits again the next time"
desk ask '{"do":"locking","on":true,"sleep":false}'
heard "may sleep" 2 "it does not wait when that is turned off"
pkill wiz-windows
sleep 2
begin
desk ask '{"do":"locking","on":true,"sleep":false}'
sleep 1
tell lock
check "the login service can have the screen locked" true
ready end
sleep 5
cat "$T/login.txt"
