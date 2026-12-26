# The corners of the screen on an X11 desktop. A rest in a corner starts its
# command once. A quick visit, a held button and a full-screen app do not, and
# nothing runs while the mouse lies still. It fails with WRONG. LIMIT=150
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
own() { echo "{\"appearance\": {\"animations\": false$1}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; }
corners=', "corner_top_left": "overview", "corner_bottom_right": "settings"'
own "$corners"
window_manager
python3 -I "$S/plain.py" Notes 200 120 560 360 2>/dev/null &
python3 -I "$S/plain.py" Letters 640 260 560 360 2>/dev/null &
desktop
seen() { xwininfo -name "$1" 2>/dev/null | grep -q IsViewable; }
is() { if seen "$2"; then echo "OK    $1"; else echo "WRONG $1: '$2' is not there"; fi; }
not() { if seen "$2"; then echo "WRONG $1: '$2' is there"; else echo "OK    $1"; fi; }
right=$((${SIZE%x*} - 1)) bottom=$((${SIZE#*x} - 1))
all="Open windows"

"$XT" move 500 60 sleep .2 move 0 0 sleep 1
is "a rest at the top left shows all windows" "$all"
"$XT" still 3 shot "$T/$PAGE-1-overview.png"
"$XT" move 500 500 key Escape sleep .5
not "Escape closes them" "$all"

"$XT" move 0 0 move 500 60 sleep .8
not "a quick visit does nothing" "$all"
"$XT" move 500 60 press move 0 0 sleep .8 release sleep .5
not "a held button means something else" "$all"
"$XT" move 500 60 sleep .1

"$XT" move $right $bottom sleep 1.5
is "a rest at the bottom right opens the settings" Settings
active() { xprop -id "$(xprop -root _NET_ACTIVE_WINDOW | sed 's/.*# //')" _NET_WM_NAME; }
active | grep -q '"Settings"' && echo "OK    and they have the keyboard" || echo "WRONG the keyboard is at $(active)"
"$XT" key Alt_L+F4 sleep .8
not "the settings are closed" Settings
"$XT" move $((right - 1)) $bottom sleep 1
not "the same stay does not start it again" Settings
"$XT" move 0 $bottom sleep 1 move 500 60 sleep .1
not "an empty corner does nothing" "$all"

# How often the part that watches wakes up while the mouse lies still.
wakes() { cat $(grep -lx corners /proc/[0-9]*/task/*/comm 2>/dev/null | sed 's/comm$/status/') | awk '/^voluntary/ {all += $2} END {print all + 0}'; }
before=$(wakes)
sleep 3
after=$(wakes)
[ "$before" -gt 0 ] && [ "$before" = "$after" ] && echo "OK    nothing runs while the mouse lies still" ||
    echo "WRONG it woke up $((after - before)) times ($before before)"

python3 -I - 2>/dev/null <<'P' &
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk
window = Gtk.Window(title="Film")
window.fullscreen(); window.show_all(); Gtk.main()
P
film=$!
"$XT" sleep 1.5 move 500 60 move 0 0 sleep 1
not "a full-screen app is left alone" "$all"
own "$corners, \"corners_full_screen\": true"
"$XT" move 500 60 sleep 2 move 0 0 sleep 1
is "it can be on over a full-screen app too" "$all"
"$XT" move 500 500 key Escape sleep .5
kill $film

own ""
sleep 2
"$XT" move 500 60 sleep .3 move 0 0 sleep 1
not "nothing happens when no corner is chosen" "$all"
[ "$(grep -lx corners /proc/[0-9]*/task/*/comm 2>/dev/null | wc -l)" = 0 ] && echo "OK    and nobody watches the mouse any more" || echo "WRONG somebody still watches the mouse"
own "$corners"
"$XT" move 500 60 sleep 1.5
"$BIN" --settings multitasking >/dev/null 2>&1
"$XT" sleep 1 still 5 shot "$T/$PAGE-2-page.png"
grep -i panic "$T/shell.log"
echo DONE
