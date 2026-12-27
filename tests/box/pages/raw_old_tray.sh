# Tray icons of older apps: a GTK status icon and a bare X11 window. Both show,
# hear clicks, open their menu and leave.
window_manager
picture() { "$XT" still shot "$T/old_tray-$1.png"; }
python3 -I "$T/tray_old.py" gtk early 4cbf7a >"$T/early.log" 2>&1 & early=$!
"$XT" sleep 1
desktop
app=$!
python3 -I "$T/tray_old.py" gtk later f2a33c >"$T/later.log" 2>&1 &
python3 -I "$T/tray_old.py" plain e0527a >"$T/plain.log" 2>&1 &
"$XT" sleep 2 click ${ARROW:-1198 875} sleep 2 still; picture 1-panel
"$XT" click 1318 442 sleep .5
picture 2-after-click
"$XT" click ${ARROW:-1198 875} sleep 1.2 click 1122 442 sleep .5
"$XT" click ${ARROW:-1198 875} sleep 1.2 rclick 1122 485 sleep 1 still; picture 3-menu
# The last entry of the menu ends the app, and its icon leaves.
"$XT" click 1152 573 sleep .8 click ${ARROW:-1198 875} sleep 1.2 still; picture 4-one-less
"$XT" key Escape sleep .3
# After a restart of ours, the icons that are left come back.
kill $app; wait $app 2>/dev/null
desktop
app=$!
"$XT" sleep 1.5 click ${ARROW:-1198 875} sleep 1.2 still; picture 5-restarted
cat "$T/early.log" "$T/later.log" "$T/plain.log"
grep -i panic "$T/shell.log"
