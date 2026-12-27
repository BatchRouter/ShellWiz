# The launcher in the middle: chosen by a click in Settings, opened with the Win
# key, with results, closed, and with animations off.
window_manager
picture() { "$XT" move 1430 300 still shot "$T/launcher-$1.png"; }
desktop
app=$!
"$BIN" --settings taskbar; "$XT" sleep 1.5 still
# The name of the second picture on the page.
"$XT" click ${PICK:-705 240} sleep .8; picture 1-launcher-chosen
"$XT" key Super_L sleep 1; picture 2-open-over-settings
"$XT" key Escape sleep .6 key Alt_L+F4 sleep .8 key Super_L sleep .8; picture 3-open
"$XT" type display sleep .8; picture 4-settings
"$XT" key Control_L+a type fire sleep .8; picture 5-app
"$XT" key Escape sleep .4 key Escape sleep .6; picture 6-closed
gsettings set org.cinnamon.desktop.interface enable-animations false; "$XT" sleep 1
"$XT" key Super_L sleep .5; picture 7-without-animations
kill $app; wait $app 2>/dev/null
grep -i panic "$T/shell.log"
