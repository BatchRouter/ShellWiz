# Every settings page, the panels, Start and the desktop with larger text. The
# program writes down each text that does not fit: cut with "…", wider than its
# place or on another one. LOOK="Largest 150" is the text size and the scale of
# the screen; without it the text is very large at 100 %. Run with
# SIZE=1920x1440 LIMIT=420.
read -r text scale <<<"${LOOK:-Largest 100}"
echo "Xft.dpi: $((96 * ${scale:-100} / 100))" | xrdb -nocpp -merge
window_manager
export PATH=$T/bin:$T/bin-apps:$T/bin-3:$T/bin-2:$PATH
: >"$CALLS"
python3 -I "$T/mock_base.py" "$CALLS" >"$T/mock.log" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" "$HOME/Desktop" && touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
echo "{\"appearance\":{\"text_size\":\"$text\"}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
echo text >"$HOME/Desktop/A letter with a rather long name.txt"
export SHELLWIZ_TEXT_CHECK=$T/texts.txt
: >"$SHELLWIZ_TEXT_CHECK"
desktop
shot_of() { "$XT" still 3 shot "$T/texts-$1.png"; }
shot_of desktop
"$BIN" --toggle; sleep 1.2; shot_of start
"$XT" key Escape sleep .5
for thing in clipboard emoji; do
    "$BIN" --do $thing; sleep 1.2; shot_of $thing
    "$XT" key Escape sleep .5
done
# The signs at the end of the bar, from the clock leftwards.
wide=${SIZE%x*} high=${SIZE#*x}
for back in 40 130 190 230; do
    "$XT" click $((wide - back * ${scale:-100} / 100)) $((high - 24 * ${scale:-100} / 100)) sleep .9
    shot_of "panel-$back"
    "$XT" key Escape sleep .5
done
"$BIN" --settings themes; sleep 1.5
eval "$(xwininfo -name Settings 2>/dev/null |
    awk '/Absolute upper-left X/{print "WX="$NF} /Absolute upper-left Y/{print "WY="$NF} / Width:/{print "WW="$NF} / Height:/{print "WH="$NF}')"
# The ids come from the code, so a new page is checked without a change here.
ids=$(cat "$S"/../../src/pages/*.rs "$S"/../../src/linux/pages/*.rs |
    awk '/const PAGE: .*Page = /{page=1} page && /^ *id: "/{split($0, part, "\""); print part[2]; page=0}')
for id in home $ids; do
    "$BIN" --settings "$id"
    sleep .9
    "$XT" move $((WX + WW * 2 / 3)) $((WY + WH / 2)) sleep .2
    "$XT" still 2 shot "$T/page-$id.png"
    # The rest of a long page is only checked once it has been seen.
    for _ in 1 2 3; do "$XT" wheel 6 sleep .35; done
done
echo "TEXT $text AT ${scale:-100} %"
sort "$SHELLWIZ_TEXT_CHECK"
echo "TEXTS THAT DO NOT FIT: $(wc -l <"$SHELLWIZ_TEXT_CHECK")"
grep -i panic "$T/shell.log"
