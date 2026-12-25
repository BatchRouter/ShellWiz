# Screenshots on X11: the picker, an area, a window, a screen, drawing, saving,
# copying, a kept picture that stays out of the next one, and the color picker.
window_manager
picture() { "$XT" still 3 shot "$T/shots-$1.png"; }
python3 -I "$S/windows.py" 2 .3 140 >"$T/windows.log" 2>&1 &
desktop
shots=$HOME/Pictures/Screenshots
count() { find "$shots" -name '*.png' 2>/dev/null | wc -l; }
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
window() { xwininfo -name "$1" 2>/dev/null | awk '/Absolute upper-left X/{x=$NF} /Absolute upper-left Y/{y=$NF} /Width/{w=$NF} /Height/{h=$NF} END{print x, y, w, h}'; }
gone() { ! xwininfo -name "$1" >/dev/null 2>&1; }

"$BIN" --do screenshot; sleep 2; picture 01-picker
"$XT" drag 100 100 520 380 hold "$T/shots-02-drag.png"; sleep 2; picture 03-editor
read -r x y w h <<<"$(window Screenshot)"; echo "editor at $x $y $w $h"
# Draw: a box, an arrow, the pen, text, a covered and a blurred part.
cx=$((x + w / 2)) cy=$((y + h / 2 + 46))
"$XT" key b drag $((cx - 190)) $((cy - 110)) $((cx - 60)) $((cy - 40))
"$XT" key a drag $((cx + 60)) $((cy - 100)) $((cx - 20)) $((cy - 20))
"$XT" key p drag $((cx + 80)) $((cy - 40)) $((cx + 180)) $((cy - 90))
"$XT" key c drag $((cx - 190)) $((cy + 20)) $((cx - 80)) $((cy + 70))
"$XT" key u drag $((cx - 40)) $((cy + 20)) $((cx + 70)) $((cy + 90))
"$XT" key t click $((cx + 90)) $((cy + 40)) sleep .3 type "Hello" key Return
sleep .5; picture 04-drawn
"$XT" key Control_L+z sleep .5; picture 05-undone
"$XT" key Control_L+s sleep 1; check "$(count)" 1 "saved"
"$XT" key Control_L+s sleep 1; check "$(count)" 2 "a second file, not over the first"
ls "$shots"; cp "$shots"/*.png "$T/" 2>/dev/null
"$XT" key Control_L+c sleep 1.5
python3 -I "$S/pages/clipboard.py" image/png "$T/clipboard.png"
check "$(head -c 4 "$T/clipboard.png" | tail -c 3)" PNG "a picture on the clipboard"
"$XT" key Control_L+Shift_L+s sleep .5; picture 06-save-as; "$XT" key Escape sleep .3
"$XT" key k sleep 2; picture 07-kept
check "$(gone Screenshot && echo closed)" closed "the editor closed"
python3 -I "$S/pages/clipboard.py" image/png "$T/clipboard2.png"
cmp -s "$T/clipboard.png" "$T/clipboard2.png" && echo "OK: still on the clipboard" || echo "NOT OK: clipboard lost"

# The kept picture is not in the next one.
"$BIN" --do screenshot; sleep 2.5; picture 08-picker-without-kept
"$XT" key Escape sleep 1; picture 09-kept-again
# The keyboard alone: an area, moved and made larger.
"$BIN" --do screenshot-area; sleep 2.5
"$XT" key Right key Right key Down key Shift_L+Right sleep .5; picture 10-keyboard-area
"$XT" key w sleep .5; picture 11-window-mode
"$XT" key s sleep .5; picture 12-screen-mode
"$XT" key p key d sleep .5; picture 13-delay-chosen
"$XT" key a key Return sleep 2; picture 14-counting
sleep 3; picture 15-after-delay
"$XT" key Escape sleep 1
check "$(gone Screenshot && echo closed)" closed "Escape leaves the editor"
# At once: the window in use and the screen.
"$BIN" --do screenshot-window; sleep 2.5; picture 16-window; "$XT" key Escape sleep .5
"$BIN" --do screenshot-screen; sleep 2.5; picture 17-screen; "$XT" key Escape sleep .5

# A click takes a window, and another one a screen.
"$BIN" --do screenshot; sleep 2.5
"$XT" key w move 250 200 sleep .5; picture 20-window-hover
"$XT" click 250 200 sleep 2; picture 21-window-clicked
"$XT" key Control_L+c key Escape sleep 1
check "$(gone Screenshot && echo closed)" closed "closed right after copying"
python3 -I "$S/pages/clipboard.py" image/png "$T/clipboard3.png"
check "$(python3 -I -c 'import struct,sys;print(*struct.unpack(">II",open(sys.argv[1],"rb").read()[16:24]))' "$T/clipboard3.png")" "300 237" "the clicked window was taken"

# Chosen in Start, which is not in the picture.
"$XT" key Super_L sleep 1.5 type "screenshot of the screen" sleep 1.5 key Return sleep 3; picture 22-from-start
"$XT" key Escape sleep .5

"$BIN" --do pick-color; sleep 2.5
"$XT" move 200 150 sleep .5; picture 18-magnifier
"$XT" key Right key Right sleep .3; picture 19-magnifier-moved
"$XT" click 200 150 sleep 1.5
python3 -I "$S/pages/clipboard.py" UTF8_STRING "$T/color.txt"
echo "color: $(cat "$T/color.txt")"
grep -q '^#[0-9a-f]\{6\}$' "$T/color.txt" && echo "OK: a color was copied" || echo "NOT OK: no color"
echo "--- left in the runtime folder"; ls "$XDG_RUNTIME_DIR" | grep -E "wiz-(shot|picture)"
grep -i -E "panic|error|not |could" "$T/shell.log" | head
