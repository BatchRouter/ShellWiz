# A mouse and a touchpad that do what was chosen, and three fingers that go
# from one workspace to the next.
source "$root/tests/vm/person.sh"
mkfifo /tmp/pad
python3 -I "$root/tests/vm/touchpad.py" <>/tmp/pad >"$T/pad.txt" 2>&1 &
for _ in $(seq 100); do grep -qs ready "$T/pad.txt" && break; sleep .2; done
fingers() {
    local before; before=$(grep -c done "$T/pad.txt")
    echo "$*" >/tmp/pad
    for _ in $(seq 100); do [ "$(grep -c done "$T/pad.txt")" -gt "$before" ] && break; sleep .1; done
    sleep .5
}
number() { desk list | awk -v name="$1" 'tolower($0) ~ name {print $1; exit}'; }
at() { if desk workspace "$2"; then echo "OK: $1"; else echo "NOT OK: $1"; fi; }
active() { if desk is "$1" active | grep -q ^OK; then echo "OK: $2"; else echo "NOT OK: $2"; fi; }
pad() { desk ask "{\"do\":\"touchpad\",\"pointing\":{\"speed\":0.0,\"even\":null,\"left_handed\":false,\"natural\":true,\"middle\":false},\"on\":\"always\",\"tap\":$1,\"drag\":true,\"rest\":true,\"scroll\":\"two_fingers\",\"click\":null}"; }
wait_for() { for _ in $(seq 200); do [ -e "$T/$1" ] && return; sleep .2; done; }
begin
# Every step of the mouse is one pixel, so the other side knows where it is.
desk ask '{"do":"mouse","speed":0.0,"even":true,"left_handed":false,"natural":false,"middle":false}'
xeyes &
sleep 3
desk ask "{\"do\":\"place\",\"id\":$(number xeyes),\"area\":[800,300,1100,500]}"
xclock &
sleep 3
desk ask "{\"do\":\"place\",\"id\":$(number xclock),\"area\":[200,300,500,500]}"
sleep 1
desk list
ready windows
wait_for typed-there
active xclock "the last window has the keyboard"
pad false
fingers tap
active xclock "a tap does nothing when that is turned off"
pad true
fingers tap
active xeyes "a tap is a click"
desk ask '{"do":"workspaces","count":3}'
fingers swipe 3 -45 0 .4
at "three fingers go to the next workspace" 1
fingers swipe 4 -45 0 .4
at "and four to the one after" 2
fingers swipe 3 -45 0 .4
at "after the last one there is nothing" 2
fingers swipe 3 45 0 .4
at "and back" 1
fingers swipe 3 45 0 .4
at "to the first" 0
fingers swipe 3 -6 0 .6
at "a short way is taken back" 0
fingers swipe 3 0 -40 .4
at "up is not a workspace" 0
fingers rest 3 -14 0 .6
ready halfway
wait_for typed-seen
fingers lift
desk ask '{"do":"swipes","workspaces":false,"on":[false,false,false,false,false,false]}'
desk ask '{"do":"workspace","number":0}'
fingers swipe 3 -45 0 .4
at "nothing moves when that is turned off" 0
ready end
sleep 5
cat "$T/pad.txt" "$T/windows.txt"
