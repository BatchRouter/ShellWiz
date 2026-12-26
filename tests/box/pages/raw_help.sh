# The pictures of the help that an ordinary desktop on X11 can show.
window_manager
source "$T/help_shared.sh"
mkdir -p "$T/bin-weather" "$T/bin-find"
# A made-up index of file names, and a made-up network and sound service.
printf '#!/bin/sh\nexit 1\n' >"$T/bin-find/plocate"
cat >"$T/bin-find/srw" <<SRW
#!/bin/sh
case "\$*" in
"--json status") echo '{"roots":1,"indexed_roots":1,"entries":3,"background_running":true}' ;;
"--json search"*) echo '{"results":[{"kind":"file","path":"$HOME/Documents/Packing list.txt"}]}' ;;
esac
SRW
chmod +x "$T/bin-find/plocate" "$T/bin-find/srw"
export PATH=$T/bin-weather:$T/bin-find:$T/bin:$PATH
: >"$CALLS"
PAGE=quick python3 -I "$T/mock_base.py" "$CALLS" >"$T/help.mock" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
made_up_weather
made_up_player
echo '[{"text":"Buy milk","done":false},{"text":"Water the plants","done":true}]' >"$config/tasks.json"
echo '{"allowed":true,"place":{"name":"Stockholm","zone":"Europe/Stockholm","lat":59.33,"lon":18.05},"unit":"celsius"}' >"$config/weather.json"
layout medium player:380:40 weather:760:40 tasks:1100:40 calendar:380:340 notes:760:340
echo "Call the baker before noon." >"$config/notes.txt"
saved ''
start_again() {
    [ -n "${app-}" ] && { kill $app; wait $app 2>/dev/null; }
    desktop
    app=$!
}
away() { "$XT" move 1430 300 sleep .3; }
start_again

away; keep desktop 720
keep taskbar 960 240 852 960 48
"$XT" rclick 300 600 sleep .8; keep desktop-menu 720
"$XT" key Escape sleep .5

"$XT" key Super_L sleep 1.2; away; keep start 640 360 180 720 672
"$XT" type cal sleep 1.5; keep search 640 360 180 720 672
"$XT" key Escape sleep .4 key Escape sleep .4 key Super_L sleep 1 type "15% of 80" sleep 1
keep sum 640 360 180 720 672
"$XT" key Escape sleep .4 key Escape sleep .4 key Escape sleep .6

"$XT" click 1286 875 sleep 1; keep quick 640 900 180 540 720
"$XT" key Escape sleep .6

"$BIN" --do screenshot; sleep 2.5
"$XT" drag 380 140 1080 600 hold "$T/shots-drag.png"
sleep 2
read -r x y w h <<<"$(window Screenshot)"
cx=$((x + w / 2)) cy=$((y + h / 2 + 46))
"$XT" key b drag $((cx - 190)) $((cy - 110)) $((cx - 60)) $((cy - 40)) \
    key a drag $((cx + 140)) $((cy + 60)) $((cx + 20)) $((cy - 20)) sleep .6
keep shot-editor 800 $x $((y - 40)) $w $((h + 40))
"$XT" key Escape sleep 1
"$BIN" --do screenshot; sleep 2.5; keep shot-picker 720
"$XT" key Escape sleep 1

"$BIN" --files "$HOME/Documents" >"$T/files.log" 2>&1 &
files=$!
"$XT" sleep 2.5 move 1430 300 still
keep files 800 180 112 1076 668
kill $files; wait $files 2>/dev/null
"$XT" sleep .5

settings_page() {
    "$BIN" --settings "$1"
    "$XT" sleep 2 move 1430 300 still
    read -r x y w h <<<"$(window Settings)"
    keep "$2" 800 $x $((y - 40)) $w $((h + 40))
}
settings_page themes themes
settings_page taskbar settings
"$XT" sleep .3

kill $app; wait $app 2>/dev/null; app=
"$BIN" --exit >/dev/null 2>&1; sleep 1
saved '"brightness":"Light"'
echo light >"$T/look"; mkdir -p "$XDG_CONFIG_HOME/shellwiz"; echo light >"$XDG_CONFIG_HOME/shellwiz/look.txt"
start_again
"$XT" key Super_L sleep 1.5; away; keep start-light 640 360 180 720 672
"$XT" key Escape sleep .5

# The edit mode of the widgets, last, because it stays open.
"$XT" rclick 300 600 sleep .8 click 345 403 sleep 1; keep widgets-edit 720
grep -i panic "$T/shell.log"
ls "$T/help"
