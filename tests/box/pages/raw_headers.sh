# Shows the title bars that other apps get next to our own.
gsettings set org.cinnamon.desktop.wm.preferences button-layout ':minimize,maximize,close'
"$BIN" >"$T/shell.log" 2>&1 &
shell=$!
sleep 3.5
kill $shell
theme=$(gsettings get org.cinnamon.desktop.interface gtk-theme)
echo "theme: $theme"
gsettings set org.cinnamon.desktop.interface gtk-theme Adwaita
/usr/libexec/csd-xsettings >"$T/xsettings.log" 2>&1 &
sleep 1.5
window_manager --replace
open() { python3 -I "$S/plain.py" "$@" 2>/dev/null & }
open "Notes" 40 40 640 200
open "A dark window with a rather long name that has to end somewhere" 40 330 640 200 dark
open "Own bar" 740 40 640 200 bar
sleep 2
gsettings set org.cinnamon.desktop.interface gtk-theme "$theme"
sleep 1.5
open "Opened after the change" 740 330 640 200
sleep 1.5
"$XT" move 10 10 still shot "$T/headers-1.png" move 660 66 sleep .5 shot "$T/headers-2.png"
# Every window has the height of the header in wiz-ui.
for title in "Notes" "A dark window with a rather long name that has to end somewhere" "Opened after the change"; do
    xprop -name "$title" _NET_FRAME_EXTENTS | grep -q ", 52, " || echo "WRONG HEIGHT: $title"
done
"$BIN" >"$T/settings.log" 2>&1 &
sleep 3
"$BIN" --settings about
sleep 1.5
"$XT" drag 720 85 620 330 sleep .5
"$XT" move 10 10 still shot "$T/headers-3.png"
# The buttons of every bar look the same as ours, pixel by pixel.
eval "$(xwininfo -name Settings | awk '/Absolute upper-left X/{print "OX="$NF} /Absolute upper-left Y/{print "OY="$NF} /Width/{print "OW="$NF}')"
ours=$((OX + OW - 129)),$((OY + 2)),128,48
"$S/compare.py" --areas "$T/headers-3.png" "$ours" 551,42,128,48 1251,42,128,48 1251,332,128,48 --out "$T/difference" ||
    echo "THE BARS DIFFER"
