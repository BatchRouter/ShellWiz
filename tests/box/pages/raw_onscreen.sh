# The keys on the screen on X11: opened by command, docked and floating, and a
# sentence typed with them into a GTK field. Run with SIZE=1440x900 LIMIT=110,
# and again with LOOK=light, LOOK="Largest 150" or LOOK=Largest for pictures.
read -r text scale <<<"${LOOK:-Normal 100}"
[ "$text" != light ] || text=Normal
echo "Xft.dpi: $((96 * ${scale:-100} / 100))" | xrdb -nocpp -merge
window_manager
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" && touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
light=
[[ $LOOK != *light* ]] || light=',"brightness":"Light"'
echo "{\"appearance\":{\"text_size\":\"$text\"$light}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
desktop
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: got '$1'"; }
picture() { "$XT" still 3 shot "$T/onscreen-$1.png"; }
field() { cat "$T/typed" 2>/dev/null; }
python3 -I "$S/pages/entry_app.py" "$T/typed" & app=$!
sleep 1.5; "$XT" focus sleep .3
"$BIN" --do on-screen-keyboard; sleep 1.5; picture 01-docked
if [ "${scale:-100}" != 100 ] || [ "$text" != Normal ]; then
    "$XT" click $((${SIZE%x*} - 25 * ${scale:-100} / 100)) $((${SIZE#*x} - 370 * ${scale:-100} / 100)) sleep .5
    picture 02-after-button
    kill $app; return 0 2>/dev/null || exit 0
fi
# Where the keys are on a 1440x900 screen with a bar of the usual height.
shift_at="84 764" back="1355 600" space="595 818"
tap() { "$XT" click $1 $2 sleep .25; }
# H i space t h e r e ! and then Backspace.
tap $shift_at; tap 665 709; tap 960 654; tap $space
for key in "644 654" "665 709" "434 654" "539 654" "434 654"; do tap $key; done
tap $shift_at; tap 254 600
check "$(field)" "Hi there!" "a sentence with Shift"
tap $back
check "$(field)" "Hi there" "Backspace"
"$XT" move $back press sleep 1.2 release sleep .5
all=$(field); [ ${#all} -lt 5 ] && echo "OK: a held key repeats" || echo "NOT OK: repeat: '$all'"
"$XT" move 434 654 press sleep .9; picture 03-accents
"$XT" move 238 600 release sleep .8
case $(field) in *é) echo "OK: a long press gives an accent" ;; *) echo "NOT OK: accent: '$(field)'" ;; esac
# Shift twice stays.
tap $shift_at; tap $shift_at; tap 211 709; tap 211 709; picture 04-locked; tap $shift_at; tap 211 709
case $(field) in *AAa) echo "OK: Shift stays until pressed again" ;; *) echo "NOT OK: caps: '$(field)'" ;; esac
# Ctrl+A and one letter in its place.
tap 74 818; tap 211 709; tap 507 764
check "$(field)" "c" "Ctrl stays for one key"
setxkbmap se; sleep 1.2; picture 05-swedish
tap $back; tap 1170 654
check "$(field)" "p" "still types after another layout"
tap 1415 553; sleep .8; picture 06-floating
"$XT" drag 700 573 400 263 sleep .5; picture 07-dragged
kill $app
"$XT" key Escape
"$BIN" --do on-screen-keyboard; sleep .8; picture 08-closed
grep -i -E "panic|keyboard|key " "$T/shell.log" | head
