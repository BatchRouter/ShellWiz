# The lock screen: a wrong password, a crash, the right password, and a screen
# that turns dark and locks on its own.
source "$root/tests/vm/person.sh"
begin
xeyes &
sleep 6
ready app
desk ask '{"do":"lock"}'
check "the screen is locked" true
sleep 4
ready locked
wait_for() { for _ in $(seq 200); do [ -e "$T/$1" ] && return; sleep .2; done; }
wait_for typed-wrong
check "a wrong password does not open" true
pkill -9 -f target/debug/wiz-lock
sleep 1
check "a crash does not open" true
timeout 5 "$T/bin/wiz-lock" 2>&1 | head -3
check "a lock screen that somebody else starts changes nothing" true
ready crashed
sleep 5
pgrep -f target/debug/wiz-lock >/dev/null && echo "OK: it is back" || echo "NOT OK: it is back"
ready back
wait_for typed-right
check "the right password opens" false
ready open
desk ask '{"do":"idle","dark":4,"lock":2}'
sleep 5
ready dark
sleep 4
check "the dark screen is locked" true
ready end
sleep 8
