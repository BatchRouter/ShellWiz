# A touch screen: each edge, a swipe that is let go halfway, a full-screen app
# that keeps its edges, a tap close to an edge, a sentence typed with fingers
# on the keys that open at a touched field, and nothing on the lock screen.
source "$root/tests/vm/person.sh"
mkfifo /tmp/glass
python3 -I "$root/tests/vm/touchscreen.py" <>/tmp/glass >"$T/glass.txt" 2>&1 &
for _ in $(seq 100); do grep -qs ready "$T/glass.txt" && break; sleep .2; done
finger() {
    local before; before=$(grep -c done "$T/glass.txt")
    echo "$*" >/tmp/glass
    for _ in $(seq 100); do [ "$(grep -c done "$T/glass.txt")" -gt "$before" ] && break; sleep .1; done
    sleep .3
}
wait_for() { for _ in $(seq 100); do [ -e "$T/$1" ] && return; sleep .2; done; }
picture() { ready "$1"; wait_for "seen-$1"; }
is() { if desk is "$1" "$2" | grep -q ^OK; then echo "OK: $3"; else echo "NOT OK: $3"; fi; }
# said WHAT WORDS...: the window manager said exactly this since the last look.
looked=0
said() {
    local what=$1 got; shift
    sleep .4
    got=$(tail -n +$((looked + 1)) "$T/heard.txt" | grep -v text_touched | tr '\n' ' ')
    looked=$(wc -l <"$T/heard.txt")
    if [ "${got% }" = "$*" ]; then echo "OK: $what"; else echo "NOT OK: $what: heard '$got'"; fi
}
begin
python3 -I "$root/tests/vm/hears.py" >"$T/heard.txt" 2>&1 & hears=$!
sleep 1
finger swipe 3 300 200 300 .4;      said "from the left" edge left high
finger swipe 1276 200 1076 200 .4;  said "from the right, above" edge right high
finger swipe 1276 600 1076 600 .4;  said "from the right, below" edge right low
finger swipe 640 796 640 596 .4;    said "from the bottom" edge bottom low
finger swipe 640 3 640 200 .4;      said "the top of an empty screen is nothing"
finger swipe 3 400 43 400 .6;       said "let go before halfway"
finger hold 3 400 53 400 .4
picture 1-halfway
finger lift
finger swipe 3 400 300 400 .4;      said "and past halfway it happens" edge left high
desk ask '{"do":"edges","on":[false,true,true,true]}'
finger swipe 3 400 300 400 .4;      said "an edge with nothing chosen"
desk ask '{"do":"edges","on":[true,true,true,true]}'
foot --fullscreen >"$T/foot.txt" 2>&1 & terminal=$!
sleep 3
finger swipe 3 400 300 400 .4;      said "a full-screen app has the first swipe"
finger swipe 3 400 300 400 .4;      said "and the second is the desktop's" edge left high
finger swipe 3 400 300 400 .4;      said "then it starts over"
sleep 3
finger swipe 640 3 640 200 .4
if desk list | grep -i "foot.*fullscreen" >/dev/null; then echo "OK: the first swipe from the top leaves it full"
else echo "NOT OK: the first swipe from the top leaves it full"; fi
finger swipe 640 3 640 200 .4
is foot maximized "the second one brings its title bar"
looked=$(wc -l <"$T/heard.txt")
finger swipe 640 3 640 200 .4;      said "from the top of a maximized window" menu
read -r x y <<<"$(desk at foot close)"
finger tap "$x" 12
sleep 2
is foot gone "a tap close to an edge is still a tap"
kill $terminal $hears 2>/dev/null
# The shell, with the keys opening at a touched field.
export DBUS_SESSION_BUS_ADDRESS=$(dbus-daemon --session --fork --print-address)
export XDG_CONFIG_HOME=$HOME/.config
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" && touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
echo '{"appearance":{"keys_on_touch":true}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
"$root/target/debug/shellwiz" >"$T/shell.txt" 2>&1 &
sleep 8
GDK_BACKEND=wayland python3 -I "$root/tests/box/pages/entry_app.py" "$T/typed" >"$T/app.txt" 2>&1 & app=$!
sleep 4
read -r x y <<<"$(desk at "Text app" middle)"
finger tap "$x" "$y"
sleep 3
picture 2-keys
# The keys of an American layout along the lower edge: Shift, h, i, space and on.
for key in "75 664" "591 609" "853 554" "529 718" "572 554" "591 609" "386 554" "479 554" "386 554"; do
    finger tap $key
done
sleep 1
picture 3-typed
if [ "$(cat "$T/typed")" = "Hi there" ]; then echo "OK: a sentence typed with fingers"
else echo "NOT OK: typed '$(cat "$T/typed")'"; fi
kill $app
"$root/target/debug/shellwiz" --do on-screen-keyboard
sleep 2
for edge in "4-left 3 300 300 300" "5-notifications 1276 200 1000 200" "6-quick 1276 600 1000 600" "7-bottom 640 796 640 560"; do
    read -r name from <<<"$edge"
    finger swipe $from .4
    sleep 2
    picture "$name"
    desk ask '{"do":"show_desktop","on":false}'
    finger tap 640 120
    sleep 1
done
desk ask '{"do":"lock"}'
check "the screen locks" true
sleep 3
python3 -I "$root/tests/vm/hears.py" >"$T/heard.txt" 2>&1 & hears=$!
looked=0
sleep 1
finger swipe 3 400 300 400 .4
finger swipe 640 796 640 560 .4
said "nothing on the lock screen"
picture 8-locked
kill $hears
ready end
sleep 2
cat "$T/glass.txt" "$T/windows.txt"
