# The same places at 100, 125, 150 and 200 %: the desktop with its bar, Start,
# the notifications from a click on the bell, a menu, a dragged icon and Settings.
# Then two displays at 150 %. X11 has one scale for all displays, so they cannot
# differ here. Run with SIZE=1920x1080 LIMIT=200.
window_manager
export PATH=$T/bin:$PATH
: >"$CALLS"
python3 -I "$T/mock_base.py" "$CALLS" >"$T/mock.log" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" "$HOME/Desktop" && touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
echo text >"$HOME/Desktop/a.txt"
wide=${SIZE%x*} high=${SIZE#*x}
picture() { "$XT" still 3 shot "$T/sharp-$1.png"; }
# at NAME PERCENT: starts the program at that scale.
start() {
    percent=$1
    echo "Xft.dpi: $((96 * percent / 100))" | xrdb -nocpp -merge
    "$BIN" >"$T/shell-$percent.log" 2>&1 &
    shell=$!
    for _ in $(seq 60); do
        xprop -name "ShellWiz Desktop" _NET_WM_OPAQUE_REGION 2>/dev/null | grep -q = && break
        sleep .2
    done
    "$XT" sleep 1.5 still
}
points() { echo $(($1 * percent / 100)); }
bar() {
    depth=$(xprop -name "ShellWiz Taskbar" _NET_WM_STRUT | grep -o '[0-9]*$')
    wanted=$(points 48)
    [ "$depth" = "$wanted" ] && echo "OK $percent: the bar keeps $depth pixels" ||
        echo "WRONG $percent: the bar keeps $depth pixels, not $wanted"
}
stop() {
    kill "$shell"
    for _ in $(seq 40); do pgrep -f "^$BIN" >/dev/null || break; sleep .2; done
}
for percent in 100 125 150 200; do
    start $percent
    bar
    picture "$percent-1-desktop"
    "$BIN" --toggle; sleep 1.2; picture "$percent-2-start"
    "$XT" key Escape sleep .6
    "$XT" click $((wide - $(points 40))) $((high - $(points 24))) sleep 1
    picture "$percent-3-notifications"
    "$XT" key Escape sleep .6
    "$XT" rclick $((wide / 2)) $((high / 3)) sleep .8; picture "$percent-4-menu"
    "$XT" key Escape sleep .5
    # The first free place of the desktop icons holds the file, below Home and Trash.
    "$XT" move "$(points 54)" "$(points 262)" sleep .3 press sleep .3 \
        move "$(points 90)" "$(points 262)" sleep .3 move $((wide / 2)) $((high / 2)) sleep .6
    picture "$percent-5-drag"
    "$XT" release sleep 1
    "$BIN" --settings themes; sleep 1.8; picture "$percent-6-settings"
    stop
    grep -i panic "$T/shell-$percent.log"
    rm -f "$XDG_CONFIG_HOME/ShellWiz/desktop-icons.json"
done
half=$((wide / 2))
output=$(xrandr | awk '/ connected/{print $1; exit}')
xrandr --setmonitor '*Left' "$half/254x$high/238+0+0" "$output"
xrandr --setmonitor Right "$half/254x$high/238+$half+0" none
start 150
picture two-1-desktop
"$BIN" --toggle; sleep 1.2; picture two-2-start
"$XT" key Escape sleep .6
"$XT" click $((half - $(points 40))) $((high - $(points 24))) sleep 1; picture two-3-notifications
"$XT" key Escape sleep .6
"$BIN" --settings themes; sleep 1.8; picture two-4-settings
stop
grep -i panic "$T/shell-150.log"
