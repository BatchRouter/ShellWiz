# A hidden taskbar: gone, back at the edge, gone again, a window that covers it,
# never again, and without animations.
window_manager
picture() { "$XT" shot "$T/bar_hide-$1.png"; }
area() { echo "$1 work area: $(xprop -root _NET_WORKAREA | cut -d= -f2 | cut -d, -f1-4)"; }
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
option() { echo "{\"appearance\": {\"hide_bar\": \"$1\"}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; }
start() { desktop; app=$!; }
stop() { kill $app; wait $app 2>/dev/null; }
option Always
start
"$XT" move 700 300 sleep 1.5 still; picture 1-hidden; area hidden
# At the edge, but not for long enough, then long enough.
"$XT" move 700 899 sleep .03 move 700 700 sleep .5; picture 2-passed
"$XT" move 700 899 sleep .15; picture 3-coming
"$XT" sleep .8; picture 4-back; area back
"$XT" move 700 300 sleep .2; picture 5-still-there
"$XT" sleep 1; picture 6-gone
# A panel holds it: Super opens Start.
"$XT" key Super_L sleep 1; picture 7-start
"$XT" key Escape sleep 1.5; picture 8-closed
# Turned off in the settings, the room is taken again.
"$BIN" --settings taskbar; "$XT" sleep 1.5 still
picture 9-settings
"$XT" click ${NEVER:-0 0} sleep 1 still; picture 10-never; area never
stop
option Covered
start
"$XT" move 700 300 sleep 1; picture 11-free; area covered
python3 -I "$T/bar_windows.py" Large:1 max & large=$!
"$XT" sleep 2 still; picture 12-maximized
"$XT" move 700 899 sleep .8; picture 13-over-it
"$XT" move 700 300 sleep 1; kill $large; "$XT" sleep 1.2 still; picture 14-free-again
python3 -I "$T/bar_windows.py" Low:1 at=300,600,400,280 & low=$!
"$XT" sleep 1.5 still; picture 15-over-its-place; kill $low; "$XT" sleep 1.5 still
# An app that asks for attention brings it back.
python3 -I "$T/bar_windows.py" Large:1 max & large=$!
"$XT" sleep 1.5
python3 -I "$T/bar_windows.py" Calls:1 urgent & calls=$!
"$XT" sleep 1.5 still; picture 16-attention
kill $calls $large; stop
gsettings set org.cinnamon.desktop.interface enable-animations false
option Always
start
"$XT" move 700 300 sleep 1; "$XT" move 700 899 sleep .15; picture 17-at-once
"$XT" sleep .3; "$XT" move 700 300 sleep .45; picture 18-gone-at-once
grep -i panic "$T/shell.log"
