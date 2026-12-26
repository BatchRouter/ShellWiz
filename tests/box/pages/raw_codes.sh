# Short codes on X11: a GTK window, a terminal, a lock screen, a program that
# holds the keyboard and what the listener costs. Run with LIMIT=240.
source "$T/a11y.sh"
window_manager
source "$T/codes_made_up.sh"
listeners() { cat /proc/[0-9]*/task/*/comm 2>/dev/null | grep -c '^shellwiz-codes'; }
restart() {
    kill "$shell" 2>/dev/null
    wait "$shell" 2>/dev/null
    "$BIN" >>"$T/shell.log" 2>&1 & shell=$!
    sleep 4
}

# Without any code, and with codes turned off, nothing listens.
mv "$codes" "$T/codes.json"
"$BIN" >"$T/shell.log" 2>&1 & shell=$!
sleep 4
check "$(listeners)" "0" "no listener without codes"
sed 's/^{"codes"/{"on": false, "codes"/' "$T/codes.json" >"$codes"
restart
check "$(listeners)" "0" "no listener while turned off"
cp "$T/codes.json" "$codes"
restart
check "$(listeners)" "2" "the listener and its watch for the lock"

python3 -I "$T/codes_app.py" "$T" >"$T/app.log" 2>&1 & app=$!
sleep 1.5
eval "$(xwininfo -name 'Codes app' | awk '/Absolute upper-left X/{print "AX="$NF} /Absolute upper-left Y/{print "AY="$NF}')"
field() { "$XT" click $((AX + ${2:-100})) $((AY + $1)) sleep .5; }
plain() { field 27 "$@"; }
secret() { field 71; }
lines() { field 140; }
empty() { "$XT" key Control_L+a key BackSpace sleep .4; }
typed() { "$XT" type "$1" sleep 1.5; }
read_of() { cat "$T/$1" 2>/dev/null; }

plain; typed "to ;mail"
check "$(read_of plain)" "to someone@example.org" "a code becomes its text"
empty; typed ";mai"; "$XT" key BackSpace sleep .3; typed "il"
check "$(read_of plain)" "someone@example.org" "Backspace while typing"
# The click is past the end of the text, so no other key is needed.
empty; typed ";ma"; plain 380; typed "il"
check "$(read_of plain)" ";mail" "not after a click in the middle"
empty; typed ";ma"; "$XT" key Left key Right sleep .3; typed "il"
check "$(read_of plain)" ";mail" "not after the arrows"
empty; typed ";ma"; sleep 6; typed "il"
check "$(read_of plain)" ";mail" "not after five seconds"

lock() {
    dbus-send --session --type=signal /org/cinnamon/ScreenSaver \
        org.cinnamon.ScreenSaver.ActiveChanged "boolean:$1"
    sleep .5
}
empty; lock true; typed ";mail"
check "$(read_of plain)" ";mail" "not while the screen is locked"
lock false; empty; typed ";mail"
check "$(read_of plain)" "someone@example.org" "again after the lock"

empty
python3 -I "$T/grab.py" "$T/grabbed" 5 & grabber=$!
sleep .5; typed ";mail"; wait "$grabber"
check "$(read_of grabbed)" "5" "nothing typed while another program holds the keyboard"

secret; typed ";mail"
check "$(read_of secret)" ";mail" "not in a password field"
lines; typed ";hi"; typed "you"
check "$(read_of lines)" $'Hello you,\nBest regards' "two lines and the cursor"
"$XT" shot "$T/codes-lines.png"
empty; typed ";now"
[[ $(read_of lines) =~ ^20[0-9]{2}-[0-9]{2}-[0-9]{2}\ [0-9]{2}:[0-9]{2}$ ]] &&
    echo "OK: the date and time" || echo "NOT OK: the date and time: got '$(read_of lines)'"
empty; python3 -I "$T/copy.py" "UTF8_STRING=copied words" >/dev/null 2>&1 & copier=$!
sleep .5; typed ";clip"
check "$(read_of lines)" "[copied words]" "the clipboard"
kill "$copier" "$app" 2>/dev/null
sleep .5

# A terminal is on the list from the start.
# The box starts no services, so its terminal needs its own.
/usr/libexec/gnome-terminal-server >"$T/term-server.log" 2>&1 &
sleep 1.5
gnome-terminal --wait -- bash -c "read -r line; printf %s \"\$line\" >$T/term; sleep 20" >"$T/term.log" 2>&1 &
sleep 3
"$XT" click 700 400 sleep .5 type ";mail" sleep 1.5 key Return sleep 1
"$XT" shot "$T/codes-terminal.png"
check "$(read_of term)" ";mail" "not in a terminal"

# Nothing but waiting, for a minute.
spent() {
    local all=0 task
    for task in /proc/[0-9]*/task/*; do
        [[ $(cat "$task/comm" 2>/dev/null) == shellwiz-codes* ]] &&
            all=$((all + $(cut -d' ' -f1 "$task/schedstat")))
    done
    echo "$all"
}
sleep 6
before=$(spent); sleep 60; after=$(spent)
echo "processor time of the listener in an idle minute: $(((after - before) / 1000)) microseconds"

grep -i -E "panic|short code" "$T/shell.log" | head
kill "$shell" 2>/dev/null
