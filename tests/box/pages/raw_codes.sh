# Short codes on X11: a GTK window and a terminal. Run with LIMIT=170.
source "$T/a11y.sh"
window_manager
source "$T/codes_made_up.sh"
desktop
python3 -I "$T/codes_app.py" "$T" >"$T/app.log" 2>&1 & app=$!
.5
eval "$(xwininfo -name 'Codes app' | awk '/Absolute upper-left X/{print "AX="$NF} /Absolute upper-left Y/{print "AY="$NF}')"
field() { "$XT" click $((AX + 100)) $((AY + $1)) sleep .5; }
plain() { field 25; }
secret() { field 70; }
lines() { field 140; }
empty() { "$XT" key Control_L+a key BackSpace sleep .4; }
typed() { "$XT" type "$1"  }
read_of() { cat "$T/$1" 2>/dev/null; }

plain; typed "to ;mail"
check "$(read_of plain)" "to someone@example.org" "a code becomes its text"
empty; typed ";mai"; "$XT" key BackSpace sleep .3; typed "il"
check "$(read_of plain)" "someone@example.org" "Backspace while typing"
empty; typed ";ma"; plain; "$XT" key End sleep .3; typed "il"
check "$(read_of plain)" ";mail" "not after a click in the middle"
empty; typed ";ma"; "$XT" key Left key Right sleep .3; typed "il"
check "$(read_of plain)" ";mail" "not after the arrows"
empty; typed ";ma";  typed "il"
check "$(read_of plain)" ";mail" "not after five seconds"
secret; typed ";mail"
check "$(read_of secret)" ";mail" "not in a password field"
lines; typed ";hi"; typed "you"
check "$(read_of lines)" $'Hello you,\nBest regards' "two lines and the cursor"
"$XT" shot "$T/codes-lines.png"
empty; typed ";now"
[[ $(read_of lines) =~ ^20[0-9]{2}-[0-9]{2}-[0-9]{2}\ [0-9]{2}:[0-9]{2}$ ]] &&
    echo "OK: the date and time" || echo "NOT OK: the date and time: got '$(read_of lines)'"
empty; python3 -I "$T/copy.py" "UTF8_STRING=copied words" >/dev/null 2>&1 & copier=$!
 typed ";clip"
check "$(read_of lines)" "[copied words]" "the clipboard"
kill "$copier" "$app" 2>/dev/null
sleep .5

# A terminal is on the list from the start.
gnome-terminal --wait -- bash -c "read -r line; printf %s \"\$line\" >$T/term; " >"$T/term.log" 2>&1 &

"$XT" shot "$T/codes-terminal.png"
"$XT" type ";mail"  key Return 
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
listeners() { cat /proc/[0-9]*/task/*/comm 2>/dev/null | grep -c '^shellwiz-codes'; }
echo "listener threads: $(listeners)"
before=$(spent);  after=$(spent)
echo "processor time of the listener in an idle minute: $(((after - before) / 1000)) microseconds"

# Turned off, nothing listens.
grep -i -E "panic|short code" "$T/shell.log" | head
