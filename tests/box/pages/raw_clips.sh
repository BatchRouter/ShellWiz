# Clipboard history: off, turned on, copies from other programs, the keyboard,
# pins across a restart, and what is never kept.
window_manager
desktop
shell=$!
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
picture() { "$XT" still 3 shot "$T/clips-$1.png"; }
copy() { python3 -I "$S/pages/copy.py" "$@" & sleep .8; }
paste() { python3 -I "$S/pages/clipboard.py" "$1" "$T/pasted"; cat "$T/pasted"; }
open_panel() { "$BIN" --do clipboard; sleep 1.2; }
pins=$XDG_CONFIG_HOME/ShellWiz/clipboard-pins

copy UTF8_STRING="copied while it was off"
open_panel; picture 01-off
"$XT" click 1222 498 sleep 1.2; picture 02-empty
check "$(grep -o '"clipboard_history": *[a-z]*' "$XDG_CONFIG_HOME/ShellWiz/desktop.json" | grep -o 'true')" true "the switch is saved"
"$XT" key Escape sleep .5

copy UTF8_STRING="The first text that was copied"
copy UTF8_STRING=$'Shopping list\nbread and butter\ncoffee\nmore that does not show'
copy UTF8_STRING="https://example.org/a/rather/long/address/that/has/no/spaces/and/has/to/break/somewhere"
python3 -I -c 'from PIL import Image, ImageDraw
i = Image.new("RGB", (640, 400), (40, 90, 160)); d = ImageDraw.Draw(i)
d.ellipse((160, 60, 480, 340), fill=(240, 190, 60)); i.save("/tmp/box/made.png")
import os; Image.frombytes("RGB", (400, 400), os.urandom(480000)).save("/tmp/box/noise.png")'
copy image/png=@"$T/made.png"
copy UTF8_STRING="hunter2" x-kde-passwordManagerHint=secret
copy UTF8_STRING="/home/somebody/file.txt" x-special/gnome-copied-files="copy"
open_panel; picture 03-entries
"$XT" key Escape sleep .5
# A password manager that closes: the window manager keeps the text, unmarked.
copy UTF8_STRING="hunter3" x-kde-passwordManagerHint=secret
kill $!; sleep 1.5
check "$(paste UTF8_STRING)" hunter3 "the window manager kept it"
open_panel; picture 03b-closed-password-manager
"$XT" key Escape sleep .5
open_panel
"$XT" type "shop" sleep .8; picture 04-filtering
"$XT" key Return sleep 1
check "$(paste UTF8_STRING | head -1)" "Shopping list" "the chosen text is on the clipboard"
open_panel; picture 05-chosen-is-first
"$XT" type "nothing like it" sleep .5; picture 06-no-match
"$XT" key Escape sleep .5

open_panel
"$XT" key Down sleep .5; picture 07-picture-selected
"$XT" key Return sleep 1
python3 -I "$S/pages/clipboard.py" image/png "$T/pasted.png"
cmp -s "$T/made.png" "$T/pasted.png" && echo "OK: the chosen picture is on the clipboard" || echo "NOT OK: no picture"

# A large picture comes in parts.
copy image/png=@"$T/noise.png"; sleep 1
open_panel; picture 08-large
"$XT" key Delete sleep .8; picture 09-deleted
# Pin the last one, which then goes to the top.
"$XT" key Down key Down key Down key Down key Down key Down key Control_L+p sleep 1; picture 10-pinned
check "$(stat -c %a "$pins")" 600 "only the person reads the pins"
# Clear with the pointer: what is pinned stays.
"$XT" click 1365 328 sleep 1; picture 11-cleared
"$XT" key Escape sleep .5

kill $shell; sleep 2
desktop
open_panel; picture 12-after-restart
"$XT" key Escape sleep .5

python3 -I "$S/pages/mock_saver.py" &
saver=$!
sleep 1
copy UTF8_STRING="copied while locked"
kill $saver; sleep .5
open_panel; picture 13-not-while-locked
"$XT" key Escape sleep .5

# Found in Start by other words.
"$XT" key Super_L sleep 1.2 type "paste history" sleep 1.2; picture 14-search
"$XT" key Escape key Escape sleep .5
"$BIN" --settings privacy; sleep 2.5; picture 15-privacy
grep -i -E "panic|clipboard|could not" "$T/shell.log" | head
