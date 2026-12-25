# The taskbar on the edges of the screen, on X11: bottom and top, with
# Start, quick settings, previews, a maximized window and one on the whole
# screen. edges_floating, edges_side and edges_side_floating do the same for the
# floating shape and for the left and the right.
# It prints the kept room and fails with WRONG.
window_manager
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
W=${SIZE%x*} H=${SIZE#*x}
picture() { "$XT" still 2 shot "$T/$PAGE-$name-$1.png"; }
option() { echo "{\"appearance\": {$1, \"show_pins\": false, \"left\": true}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; }
start() { desktop; app=$!; }
stop() { kill $app $notes; wait $app $notes 2>/dev/null; sleep .5; }
# Where the bar can be seen: left top width height.
bar() {
    xwininfo -shape -name "ShellWiz Taskbar" | sed -n 's/.*shape extents: *\([0-9]*\)x\([0-9]*\)+\(-\?[0-9]*\)+\(-\?[0-9]*\).*/\3 \4 \1 \2/p' | tail -1
}
window_of() { xwininfo -name "ShellWiz Taskbar" | awk '/Absolute upper-left X/{x=$NF} /Absolute upper-left Y/{y=$NF} END{print x, y}'; }
# at ALONG: the point so far from the start of the bar, in its middle.
at() {
    local wx wy x y w h
    read -r wx wy <<<"$(window_of)"
    read -r x y w h <<<"$(bar)"
    case $edge in
        Bottom | Top) echo "$((wx + x + $1)) $((wy + y + h / 2))" ;;
        *) echo "$((wx + x + w / 2)) $((wy + y + $1))" ;;
    esac
}
# The window with its frame: left top width height.
frame() {
    local id x y w h l r t b
    id=$(xwininfo -name "$1" | awk '/Window id/{print $4}')
    read -r x y w h <<<"$(xwininfo -id "$id" | awk '/Absolute upper-left X/{x=$NF} /Absolute upper-left Y/{y=$NF} /Width:/{w=$NF} /Height:/{h=$NF} END{print x, y, w, h}')"
    IFS=', ' read -r l r t b <<<"$(xprop -id "$id" _NET_FRAME_EXTENTS | sed -n 's/.*= //p')"
    echo "$((x - ${l:-0})) $((y - ${t:-0})) $((w + ${l:-0} + ${r:-0})) $((h + ${t:-0} + ${b:-0}))"
}
check() {
    if [ "$2" = "$3" ]; then echo "OK    $name $1: $2"; else echo "WRONG $name $1: $2, not $3"; fi
}
# What has to be left for windows next to a bar of this depth.
free() {
    case $edge in
        Bottom) echo "0 0 $W $((H - $1))" ;;
        Top) echo "0 $1 $W $((H - $1))" ;;
        Left) echo "$1 0 $((W - $1)) $H" ;;
        Right) echo "0 0 $((W - $1)) $H" ;;
    esac
}
for edge in ${EDGES:-Bottom Top}; do
    for shape in ${SHAPES:-Full}; do
        name=${edge,,}-${shape,,}
        depth=48
        case $edge in Left | Right) depth=56 ;; esac
        [ $shape = Floating ] && depth=$((depth + 8))
        option "\"bar_position\": \"$edge\", \"bar_shape\": \"$shape\""
        start
        python3 -I "$T/bar_windows.py" Notes:2 at=420,240,420,300 & notes=$!
        "$XT" sleep 1.5 move 700 450 sleep .5; picture 1-bar
        echo "$name bar: $(bar) in the window at $(window_of)"
        check "kept room" "$(xprop -root _NET_WORKAREA | cut -d= -f2 | cut -d, -f1-4 | tr -d ',' | xargs)" "$(free $depth)"
        "$BIN" --toggle; sleep 1; picture 2-start; "$BIN" --toggle; sleep .6
        "$BIN" --do quick; sleep 1.2; picture 3-quick; "$BIN" --do quick; sleep .6
        along=229
        case $edge in Left | Right) along=114 ;; esac
        read -r px py <<<"$(at $along)"
        "$XT" move 700 450 sleep .3 move $px $((py - 1)) sleep .1 move $px $py sleep 1.3; picture 4-previews
        "$XT" move 700 450 sleep .8
        "$XT" rclick $px $py sleep 1; picture 5-menu; "$XT" click 700 450 sleep .6
        read -r px py <<<"$(at 28)"
        "$XT" move $px $((py - 1)) sleep .1 move $px $py sleep 1.2; picture 6-name
        "$XT" move 700 450 sleep .5
        "$BIN" --do calendar; sleep 1; picture 7-calendar; "$BIN" --do calendar; sleep .6
        python3 -I "$T/bar_windows.py" Large:1 max & large=$!
        "$XT" sleep 1.5; picture 8-maximized
        check "maximized window" "$(frame 'Large document 1')" "$(free $depth)"
        kill $large; sleep .4
        python3 -I "$T/bar_windows.py" Whole:1 full & whole=$!
        "$XT" sleep 1.5; picture 9-fullscreen
        check "window on the whole screen" "$(frame 'Whole document 1')" "0 0 $W $H"
        kill $whole
        stop
    done
done
grep -i panic "$T/shell.log"
