# Films settings pages that slide in from the side they are on in the list:
# down, up and several in a row, then an option found by search and the same
# without animations.
window_manager
desktop
film() { "$(dirname "$XT")/film.py" "$T/page_motion-$1.png" "$2" "${@:3}" & filming=$!; sleep .4; }
picture() { "$XT" move 1400 450 still shot "$T/page_motion-$1.png"; }
page() { "$BIN" --settings "$1"; }
"$BIN" --settings sound
sleep 2
eval "$(xwininfo -name Settings 2>/dev/null |
    awk '/Absolute upper-left X/{print "WX="$NF} /Absolute upper-left Y/{print "WY="$NF}')"
: "${WX:=220}" "${WY:=52}"
area="$((WX + 180)) $((WY + 40)) 810 600"
picture 1-sound
film down 1.5 $area; page keyboard; wait $filming; picture 2-keyboard
film up 1.5 $area; page display; wait $filming; picture 3-display
film fast 2 $area; page themes; page about; page network; page taskbar; wait $filming; picture 4-taskbar
gsettings set org.cinnamon.desktop.interface enable-animations false
sleep 2
film off 1.5 $area; page keyboard; wait $filming; picture 5-off
grep -i panic "$T/shell.log"
