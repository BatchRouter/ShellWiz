# Keys alone. Each place is gone through with Tab and Shift+Tab into
# a .walk file, and the lines of keys.txt say OK or NOT OK. Run with LIMIT=560,
# and once more with LOOK=contrast.
window_manager
export PATH=$T/bin:$PATH
: >"$CALLS"
python3 -I "$T/mock_base.py" "$CALLS" >"$T/keyboard.mock" 2>&1 &
source "$T/a11y.sh"
desktop
"$XT" move 1439 0
check() { case $2 in *"$1"*) echo "OK: $3" ;; *) echo "NOT OK: $3: got '$2'" ;; esac >>"$T/keys.txt"; }
focus() { "$XT" still 3; "$S/access.py" focus 2>>"$T/access.err"; }
tree() { "$XT" still 3; "$S/access.py" tree 2>>"$T/access.err"; }
picture() { "$XT" still 3 shot "$T/keyboard-$1.png"; }
walk() { "$S/access.py" walk "$T" "$1" >>"$T/keys.txt" 2>>"$T/access.err"; }
to_bar() { "$BIN" --do taskbar; sleep 1.2; }
# Tab until the control whose name begins so has the keyboard.
tab_to() {
    for _ in $(seq 30); do
        case $(focus | cut -f3) in "$1"*) return ;; esac
        "$XT" key Tab
    done
    echo "NOT OK: Tab never came to $1" >>"$T/keys.txt"
}

python3 -I "$S/pages/entry_app.py" "$T/typed" & app=$!
sleep 2; "$XT" focus
before=$(xprop -root _NET_ACTIVE_WINDOW)
to_bar
check "Start" "$(focus)" "the keyboard comes to the taskbar"
picture 01-taskbar
"$XT" key Right; check "Search" "$(focus)" "arrows move along the taskbar"
"$XT" key Left key Escape sleep 1
check "$before" "$(xprop -root _NET_ACTIVE_WINDOW)" "Escape gives the keyboard back to the window"
kill $app; sleep 1.5

to_bar; walk taskbar
"$XT" key Escape sleep .5
to_bar; tab_to "Network"; "$XT" key Return sleep 1.2
picture 02-quick
walk quick
"$XT" key Escape sleep 1
check "Network" "$(focus)" "Escape returns to the button that opened"
tab_to "Calendar"; "$XT" key Return sleep 1.2
"$XT" key Tab sleep .3; picture 03-calendar
tab_to "$(date +%a), "; day=$(focus | cut -f3)
"$XT" key Right sleep .5; next=$(focus | cut -f3)
[ "$day" != "$next" ] && echo "OK: arrows move in the days, to $next" >>"$T/keys.txt" ||
    echo "NOT OK: arrows did not move from $day" >>"$T/keys.txt"
walk calendar
"$XT" key Escape sleep 1
check "Calendar" "$(focus)" "Escape returns from the calendar"
"$XT" key Escape sleep .5
"$XT" key Super_L sleep 1.2
picture 04-start
walk start
"$XT" key Escape sleep .5
"$XT" key Super_L sleep 1 type "se" sleep 1.5
walk search
"$XT" key Escape key Escape sleep .8

# The menu of an app, and moving a pinned one.
to_bar; tab_to "Firefox"
"$XT" key Shift_L+F10 sleep 1.2; picture 05-app-menu
check "App menu" "$(tree)" "Shift+F10 opens the menu of an app"
walk app-menu
"$XT" key Escape sleep .8 key Escape sleep .5
apps() { tree | awk -F'\t' '$2 == "push button" { print $3 }' | grep -n -E '^(Firefox|Google)'; }
to_bar; tab_to "Firefox"; first=$(apps)
"$XT" key Control_L+Right sleep 1.5
now=$(apps)
[ "$first" != "$now" ] && echo "OK: Ctrl and an arrow move a pinned app" >>"$T/keys.txt" ||
    echo "NOT OK: Ctrl and an arrow did not move: $now" >>"$T/keys.txt"
"$XT" key Control_L+Left sleep 1 key Escape sleep .5
# The desktop: the windows go away, an icon has the keyboard, and Escape brings
# the windows back.
python3 -I "$S/pages/entry_app.py" "$T/typed" & app=$!
sleep 2; "$XT" focus
before=$(xprop -root _NET_ACTIVE_WINDOW)
"$BIN" --do desktop; sleep 2
check "Desktop	toggle button	Home" "$(focus)" "the keyboard comes to the first icon"
picture 07-desktop
"$XT" key Down; check "Trash" "$(focus)" "arrows move along the icons"
"$XT" key Menu sleep 1.2; picture 08-icon-menu
check "push button	Open" "$(tree)" "the menu key opens the menu of an icon"
"$XT" key Escape sleep .8 key Escape sleep 2
check "$before" "$(xprop -root _NET_ACTIVE_WINDOW)" "Escape brings the window back"
picture 09-window-back
kill $app; sleep 1
"$BIN" --do desktop; sleep 1.5
walk desktop
"$XT" key Escape sleep .8

cat "$T/keys.txt"
grep -i panic "$T/shell.log"
