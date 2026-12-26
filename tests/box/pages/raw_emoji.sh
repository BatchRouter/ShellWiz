# Emoji and symbols on X11: opened, searched, typed into a GTK field and read
# back, skin tones, used last, and the looks.
window_manager
desktop
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: got '$1'"; }
picture() { "$XT" still 3 shot "$T/emoji-$1.png"; }
python3 -I "$S/pages/entry_app.py" "$T/typed" & app=$!
sleep 2; "$XT" focus
open_panel() { "$BIN" --do emoji; sleep 1.5; }
# What the field holds after a sign was chosen by searching for it.
typed() {
    : >"$T/typed.before"; cat "$T/typed" 2>/dev/null >"$T/typed.before"
    open_panel
    "$XT" type "$1" sleep .8 key Return sleep 1.8
    local all
    all=$(cat "$T/typed" 2>/dev/null)
    printf %s "${all#"$(cat "$T/typed.before")"}"
}
open_panel; picture 01-opened
"$XT" key Escape sleep .8
check "$(typed "euro")" "€" "one character"
check "$(typed "grinning face")" "😀" "one above U+FFFF"
check "$(typed "sweden")" "🇸🇪" "a flag"
check "$(typed "family man woman girl")" "👨‍👩‍👧" "a family"
check "$(typed "a with ring")" "å" "a letter with an accent"
open_panel; picture 02-used-last
"$XT" type "arrow" sleep .8; picture 03-search
"$XT" key Right key Right key Down sleep .5; picture 04-moved
"$XT" key Escape sleep .5; picture 05-escape-clears
"$XT" type "waving hand" sleep .8; picture 06-hand
# The first cell of the grid.
"$XT" rclick 1051 505 sleep .8; picture 07-tones
cp "$T/typed" "$T/typed.before"
"$XT" click 1250 806 sleep 2; picture 07b-after-tone
all=$(cat "$T/typed"); check "${all#"$(cat "$T/typed.before")"}" "👋🏽" "a skin tone"
check "$(typed "thumbs up")" "👍🏽" "the tone holds for others"
open_panel
# Tab goes from the field to the groups.
"$XT" key Tab key Tab key Tab sleep .5; picture 08-tab-focus
"$XT" key Return sleep .8; picture 09-group
"$XT" key Escape sleep .8
# Shift keeps the panel open.
: >"$T/typed.before"; cp "$T/typed" "$T/typed.before"
open_panel
"$XT" type "euro" sleep .6 key Shift_L+Return sleep 1.5 key Return sleep 1.8
all=$(cat "$T/typed"); check "${all#"$(cat "$T/typed.before")"}" "€€" "two with Shift+Enter"
open_panel; picture 10-used-last
"$XT" key Escape sleep .8
# A long press shows the tones too, and a group scrolls.
open_panel
"$XT" type "waving hand" sleep .8 move 1051 505 press sleep 1.2 release sleep .8; picture 11-long-press
"$XT" key Escape key Escape sleep .5
"$XT" key Tab key Tab key Tab key Return sleep .8
"$XT" move 1220 600 wheel 6 sleep .8; picture 12-scrolled
"$XT" key Escape sleep .5
kill $app
"$BIN" --settings keyboard; sleep 2.5; picture 13-settings
grep -i -E "panic|emoji|sign|clipboard" "$T/shell.log" | head
