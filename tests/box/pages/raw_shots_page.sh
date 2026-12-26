# A screenshot of a whole page on X11: a window, a part of it, the window in use
# at once, and one that ends early because the mouse is moved. Every row of the
# page has to be there once.
window_manager
desktop
python3 -I "$S/pages/long_page.py" "$T" 3000 >"$T/page.log" 2>&1 &
sleep 2
shots=$HOME/Pictures/Screenshots
picture() { "$XT" still 3 shot "$T/page-$1.png"; }
# save <name> [part]
save() {
    for _ in $(seq 60); do xwininfo -name Screenshot >/dev/null 2>&1 && break; sleep .25; done
    sleep 1; picture "$1"
    "$XT" key Control_L+s sleep 2 key Escape sleep 1
    mv "$shots"/*.png "$T/taken-$1.png" && python3 -I "$S/pages/whole_page.py" "$T/taken-$1.png" "$T/page.png" $2
}
top() { "$XT" move "$cx" "$cy"; python3 -I "$S/pages/scroll.py" "$cx" "$cy" -80; sleep .5; }
read -r x y w h < <(xwininfo -name "Long page" | awk '/Absolute upper-left X/{x=$NF} /Absolute upper-left Y/{y=$NF} /Width/{w=$NF} /Height/{h=$NF} END{print x, y, w, h}')
cx=$((x + w / 2)) cy=$((y + h / 2)); echo "window at $x $y $w $h"
"$BIN" --do screenshot; sleep 2
"$XT" key w key l move $((cx + 30)) $((cy + 20)) sleep .5; picture 0-picker
"$XT" click $((cx + 30)) $((cy + 20)); save 1-window
top
"$BIN" --do screenshot; sleep 2
"$XT" key l drag $((x + 2)) $((y + 60)) $((x + w - 20)) $((y + 380)); save 2-part part
top
"$XT" click $((x + 80)) $((y + 20))
"$BIN" --do screenshot-page; save 3-at-once
top
"$BIN" --do screenshot-page; sleep 2.2; "$XT" move 30 700; save 4-ended-early part
grep -i panic "$T"/*.log
