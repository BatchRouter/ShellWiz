# Dragging tray icons: from the panel to the bar, along the bar, within the
# panel, given up with Escape, after a restart, after one app is gone and back,
# and with animations off.
window_manager
picture() { "$XT" still shot "$T/tray-$1.png"; }
tray() { python3 -I "$T/app_made_up.py" "$1" 0 tray="$2" >>"$T/tray.log" 2>&1 & "$XT" sleep .8; }
stop() { kill $app; wait $app 2>/dev/null; }
desktop
app=$!
tray amber f2a33c; amber=$!
tray berry e0527a
tray cedar 4cbf7a
"$XT" click ${ARROW:-1198 875} sleep 1.2 still; picture 1-panel
# drag FROM_X FROM_Y TO_X TO_Y NAME: with a picture on the way and before letting go.
drag() {
    "$XT" move "$1" "$2" sleep .3 press sleep .2 move "$1" $(($2 - 12)) sleep .1
    "$XT" move $((($1 + $3) / 2)) $((($2 + $4) / 2)) sleep .5; picture "$5-way"
    "$XT" move "$3" "$4" sleep .5; picture "$5-there"
    "$XT" release sleep 1; picture "$5-done"
}
tray dune 5c9ded
"$XT" sleep 5.5 still
# Cedar goes to the bar, then Amber in front of it.
drag 1122 485 1160 875 2-first
drag 1122 442 1128 875 3-second
# Within the panel: what is last there goes first.
drag 1318 442 1110 442 4-panel
# Along the bar, given up with Escape.
"$XT" move 1163 875 sleep .3 press sleep .2 move 1150 875 move 1125 875 sleep .5; picture 5-before-escape
"$XT" key Escape sleep .6; picture 5-escape
"$XT" release sleep 1; picture 5-released
stop
desktop
app=$!
picture 6-restart
# Gone and back: it takes its old place.
kill $amber; "$XT" sleep 1.5 still; picture 7-gone
tray amber f2a33c
"$XT" sleep 1.5 still; picture 8-back
"$XT" move 1163 875 sleep .5 click 1163 875 sleep 1
gsettings set org.cinnamon.desktop.interface enable-animations false
"$XT" sleep 2 click ${ARROW:-1198 875} sleep 1.2 still; picture 9-still-panel
# Back behind the arrow, by dropping it on the arrow.
drag 1160 875 1198 875 9-arrow
cat "$T/tray.log"
grep -i panic "$T/shell.log"
