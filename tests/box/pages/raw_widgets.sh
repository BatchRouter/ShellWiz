# The widgets: as they were, their edit mode, adding, moving, sizing, removing,
# notes and what is left after a restart.
window_manager
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME"
desktop
app=$!
picture() { "$XT" still shot "$T/widgets-$1.png"; }
"$XT" move 600 500; picture 1-before
"$XT" rclick 500 200 sleep .6; picture 2-menu
"$XT" click 550 477 sleep .8 move 600 500; picture 3-edit
"$XT" click 562 70 sleep .5 click 582 70 sleep .5 click 571 70 sleep .8 move 600 560; picture 4-added
# Drag the network card to the left, and past the edge of the screen.
"$XT" drag 720 640 200 500 sleep .8; picture 5-dragged
"$XT" drag 200 500 2 2 sleep .8; picture 6-edge
# Network large, system load removed, and Done.
"$XT" click 757 147 sleep .8 click 1390 560 sleep .8; picture 7-sized
xprop -root _NET_ACTIVE_WINDOW
"$XT" key Escape sleep 1.5 move 600 600; picture 8-done
"$XT" click 720 420 sleep .5 type "milk and bread" sleep 2; picture 9-note
echo "note saved: $(cat "$XDG_CONFIG_HOME/ShellWiz/notes.txt" 2>&1)"
kill $app; wait $app 2>/dev/null
desktop
"$XT" move 600 600 sleep 2; picture 10-after-restart
grep -c "milk" "$T/shell.log"; grep -i panic "$T/shell.log"
cat "$XDG_CONFIG_HOME/ShellWiz/widgets.json"
