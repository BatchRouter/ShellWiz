# Text out of a picture: the reader is missing and gets installed, a dark and a
# light letter, joined lines, a changed word, and the button in the editor.
# Needs Tesseract with English and Swedish in LABWC_ROOT.
if [ ! -x "$LABWC_ROOT/usr/bin/tesseract" ]; then
    echo "Left out: there is no Tesseract in LABWC_ROOT."
    return 0
fi
check() { if [ "$1" = "$2" ]; then echo "OK: $3"; else echo "NOT OK: $3: $1"; fi; }
has() { if grep -qF -- "$1" "$T/words.txt"; then echo "OK: $2"; else echo "NOT OK: $2:" && cat "$T/words.txt"; fi; }
picture() { "$XT" still 3 shot "$T/words-$1.png"; }
copied() { python3 -I "$S/pages/clipboard.py" UTF8_STRING "$T/words.txt"; }
place() { xwininfo -name "$1" 2>/dev/null | awk '/Absolute upper-left X/{x=$NF} /Absolute upper-left Y/{y=$NF} /Width/{w=$NF} /Height/{h=$NF} END{print x, y, w, h}'; }
# The words are copied when they are there, which takes longer on a busy computer.
read_it() { for _ in $(seq 40); do copied 2>/dev/null; [ -s "$T/words.txt" ] && ! cmp -s "$T/words.txt" "$T/words-before.txt" && break; sleep .5; done; cp "$T/words.txt" "$T/words-before.txt"; sleep .5; }
open() { xwininfo -name "$1" >/dev/null 2>&1 && echo open; }

window_manager
mkdir -p "$HOME/programs"; export PATH=$HOME/programs:$PATH LANG=sv_SE.UTF-8
: >"$CALLS"
PAGE=reader python3 -I "$T/mock_base.py" "$CALLS" >"$T/reader.mock" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
python3 -I "$S/pages/letter.py" dark &
letter=$!
desktop
sleep 1

"$BIN" --do copy-text; sleep 2.5
"$XT" drag 62 62 530 225 sleep 1.5; picture 01-missing
read -r x y w h <<<"$(place "Text in the picture")"; echo "window at $x $y $w $h"
touch "$HOME/refused"
"$XT" key space sleep 1.5; picture 02-refused
check "$(open "Text in the picture")" open "the question stays after a refusal"
rm "$HOME/refused"
"$XT" key space sleep .7; picture 03-installing
read_it; picture 04-read
grep -E "Install" "$CALLS"
check "$(grep -c "InstallPackages 2 tesseract-ocr tesseract-ocr-eng tesseract-ocr-swe" "$CALLS")" 2 "the reader and both languages, not the game"
copied
has "Call +1 (555) 010-7788 or write to" "a line with a number"
has "anna.lind@example.org about order #A-20417." "an address"
has "Vi ses på torsdag, hälsar Åsa och Örjan" "a line in the other language"
has "1,249.50 EUR (25% off)" "a line with signs"
cp "$T/words.txt" "$T/words-dark.txt"

# Change a word, copy with the button, join the lines.
"$XT" key Control_L+End type "Bye" sleep .3
"$XT" key Control_L+a key Control_L+c sleep 1; copied
has "ÖrjanBye" "what was typed is copied with the keys"
"$XT" click $((x + 160)) $((y + h - 36)) sleep 1.2; picture 05-joined; copied
has "14:30 Call +1 (555) 010-7788 or write to anna.lind@example.org about order" "joined lines"
# Again in English alone, which knows no å.
"$XT" click $((x + 300)) $((y + h - 36)) sleep .6; picture 05-languages
cp "$T/words.txt" "$T/words-before.txt"; "$XT" key Down key Return; read_it; picture 05-english
has "halsar Asa och Orjan" "read again in English"
"$XT" key Escape sleep .8
check "$(open "Text in the picture")" "" "Escape closes it"
copied
has "halsar Asa och Orjan" "still there after closing"

# The same in light, through the editor.
kill $letter; python3 -I "$S/pages/letter.py" & sleep 1.5
"$BIN" --do screenshot-area; sleep 2.5
"$XT" drag 62 62 530 225 sleep 2.5; picture 06-editor
read -r x y w h <<<"$(place Screenshot)"
"$XT" key r; read_it; picture 07-light
has "Meeting notes for Thursday, 14:30" "read from the editor"
check "$(open Screenshot)" open "the editor stays open"
"$XT" key Escape sleep .5 key Escape sleep .5

# Nothing to read.
"$BIN" --do copy-text; sleep 2.5
"$XT" drag 700 500 800 560 sleep 2.5; picture 08-nothing
"$XT" key Escape sleep .5
echo "--- left in the runtime folder"; ls "$XDG_RUNTIME_DIR" | grep -E "wiz-(shot|picture)"
grep -i -E "panic|error|not |could" "$T/shell.log" | head
