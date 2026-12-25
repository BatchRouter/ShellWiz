# A hidden taskbar on a side edge: gone, on its way, back, and gone again. Then
# without animations, and floating on the other side. It fails with WRONG.
window_manager
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
picture() { "$XT" shot "$T/$PAGE-$1.png"; }
option() { echo "{\"appearance\": {\"bar_position\": \"$1\", \"bar_shape\": \"$2\", \"hide_bar\": \"Always\"}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; }
start() { desktop; app=$!; }
stop() { kill $app; wait $app 2>/dev/null; sleep .5; }
area() {
    local got
    got=$(xprop -root _NET_WORKAREA | cut -d= -f2 | cut -d, -f1-4 | tr -d ',' | xargs)
    if [ "$got" = "0 0 1440 900" ]; then echo "OK    $1 keeps no room"; else echo "WRONG $1 keeps room: $got"; fi
}
option Left Full
start
"$XT" move 700 300 sleep 1.5 still; picture 1-hidden; area left
"$XT" move 0 450 sleep .17; picture 2-coming
"$XT" sleep .8; picture 3-back
"$XT" move 700 300 sleep 1.6; picture 4-gone
stop
option Right Floating
start
"$XT" move 700 300 sleep 1.5 still; picture 5-right-hidden; area right
"$XT" move 1439 450 sleep 1; picture 6-right-back
"$XT" sleep 1.2; picture 6-still-there
"$XT" move 700 300 sleep 1.6; picture 7-right-gone
stop
gsettings set org.cinnamon.desktop.interface enable-animations false
option Left Floating
start
"$XT" move 700 300 sleep 1; "$XT" move 0 450 sleep .17; picture 8-at-once
"$XT" sleep .3; "$XT" move 700 300 sleep .5; picture 9-gone-at-once
stop
option Top Full
start
"$XT" move 700 300 sleep 1; "$XT" move 700 0 sleep .5; picture 10-top-at-once
grep -i panic "$T/shell.log"
