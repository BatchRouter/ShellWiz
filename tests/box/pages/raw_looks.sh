# The desktop with its widgets, Start, search, every panel and the menus, for
# LOOK=light, LOOK=contrast or both.
window_manager
mkdir -p "$HOME/Desktop" "$HOME/pictures" "$XDG_CONFIG_HOME/ShellWiz" "$T/bin-weather"
config=$XDG_CONFIG_HOME/ShellWiz
picture() { "$XT" still shot "$T/looks-$1.png"; }
export PATH=$T/bin-weather:$PATH
source "$T/widgets_made_up.sh"
made_up_weather
made_up_pictures "$HOME/pictures"
made_up_player
echo text >"$HOME/Desktop/Letter.txt"
echo '[{"text":"Buy milk","done":false},{"text":"Water the plants","done":true}]' >"$config/tasks.json"
echo '{"allowed":true,"place":{"name":"Stockholm","zone":"Europe/Stockholm","lat":59.33,"lon":18.05},"unit":"celsius"}' >"$config/weather.json"
layout medium player:160:30 tasks:540:30 weather:160:330 notes:540:330 network:920:30 \
    battery:920:330 worldclock:160:600 calendar:540:600
desktop
"$XT" move 100 800 sleep 4 still; picture 01-widgets
"$XT" key Super_L sleep 1; picture 02-start
"$XT" type "se" sleep 1.5; picture 03-search
"$XT" key Escape sleep .3 key Escape sleep .3 key Escape sleep .5
number=3
for spot in 1194 1228 1258 1286 1384 1406; do
    number=$((number + 1))
    "$XT" click $spot 875 sleep .6; picture 0$number-panel
    "$XT" key Escape sleep .4
done
"$XT" rclick 100 500 sleep .6; picture 10-desktop-menu
"$XT" key Escape sleep .4 rclick 694 875 sleep .8; picture 11-app-menu
"$XT" key Escape sleep .4
command -v notify-send >/dev/null && notify-send "Ada wrote" "Dinner at seven? There is soup."
"$XT" sleep 1; picture 12-message
grep -i panic "$T/shell.log"
