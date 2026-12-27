# Films of our own window manager: an app that is closed, one that ends without
# a word, an old X11 app, the way to another workspace and back, and the same
# way with a change of mind. A minimized window must not show up on the way.
size
windows=$S/../../window-manager/target/debug/wiz-windows
env LD_LIBRARY_PATH="${LABWC_ROOT:+$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu}" "$windows" --window "$SIZE" >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
WIZ_WINDOWS=$(sed -n "s/^WIZ_WINDOWS=//p" "$T/windows.log")
export WIZ_WINDOWS
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
ask() { python3 -I "$S/desk.py" ask "$1" >/dev/null; }
number() { python3 -I "$S/desk.py" list | awk -v name="$1" 'tolower($0) ~ name {print $1; exit}'; }
film() { "$S/film.py" "$T/motion-$1.png" 1.2 0 0 1440 900 >"$T/film-$1.txt" & filming=$!; sleep .3; }
# How many different pictures the film has after the first one.
changes() {
    wait $filming
    local n; n=$(sed 's/.*changes at ms \[\(.*\)\]/\1/' "$T/film-$1.txt" | tr ',' '\n' | grep -c '[0-9]')
    if [ "$n" "$2" "$3" ]; then echo "OK   $1: $n pictures"; else echo "WRONG $1: $n pictures"; fi
}
same() {
    if cmp -s "$T/motion-$1.png" "$T/motion-$2.png"; then echo "OK   $1 looks like $2"; else echo "WRONG $1 differs from $2"; fi
}
foot() {
    inner env LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" \
        "$LABWC_ROOT/usr/bin/foot" --title "$1" sh -c 'seq 40; exec cat' >>"$T/foot.log" 2>&1 &
}
foot Closed; sleep 1.5
"$XT" shot "$T/motion-0-open.png"
python3 -I "$S/desk.py" list
film 1-closed; ask "{\"do\":\"close\",\"id\":$(number closed)}"; changes 1-closed -ge 4
foot Killed; sleep 1.5
film 2-killed; pkill -f -- "--title Killed"; changes 2-killed -ge 4
inner xeyes & sleep 1.5
film 3-old-app; ask "{\"do\":\"close\",\"id\":$(number xeyes)}"; changes 3-old-app -ge 4
foot Small; sleep 1.5
ask "{\"do\":\"minimize\",\"id\":$(number small)}"
foot First; sleep 1.5
ask '{"do":"workspaces","count":2}'
film 4-next; ask '{"do":"workspace","number":1}'; changes 4-next -ge 4
"$XT" shot "$T/motion-5-empty.png"
film 6-back; ask '{"do":"workspace","number":0}'; changes 6-back -ge 4
"$XT" still shot "$T/motion-7-back.png"
film 8-quick; ask '{"do":"workspace","number":1}' & sleep .08
ask '{"do":"workspace","number":0}'; changes 8-quick -ge 4
"$XT" still shot "$T/motion-9-back.png"
same 9-back 7-back
ask '{"do":"animate","on":false}'
film 10-still; ask "{\"do\":\"close\",\"id\":$(number first)}"; changes 10-still -le 1
echo "--- window manager"
cat "$T/windows.log"
