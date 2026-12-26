# The player, tasks, photos and weather widgets in their three sizes, with a
# made-up player and a made-up program in the place of the weather service.
window_manager
mkdir -p "$HOME/Desktop" "$HOME/pictures" "$XDG_CONFIG_HOME/ShellWiz" "$T/bin-weather"
config=$XDG_CONFIG_HOME/ShellWiz
picture() { "$XT" still shot "$T/widgets_new-$1.png"; }
export PATH=$T/bin-weather:$PATH
source "$T/widgets_made_up.sh"
made_up_weather
made_up_pictures "$HOME/pictures"
made_up_player
echo '[{"text":"Buy milk","done":false},{"text":"Call the plumber about the kitchen sink that drips","done":false},{"text":"Water the plants","done":true}]' >"$config/tasks.json"
echo '{"allowed":true,"place":{"name":"Stockholm","zone":"Europe/Stockholm","lat":59.33,"lon":18.05},"unit":"celsius"}' >"$config/weather.json"
for size in small medium large; do
    layout "$size" player:300:30 tasks:680:30 photos:300:420 weather:680:420
    desktop
    app=$!
    "$XT" move 100 800 sleep 5 still; picture "1-$size"
    kill $app; wait $app 2>/dev/null
done
echo "asked:"; cat "$CALLS"
# Nothing plays, and the edit mode over all four.
kill "$player"; wait "$player" 2>/dev/null
layout medium player:300:30 tasks:680:30 photos:300:420 weather:680:420
desktop
app=$!
"$XT" move 100 800 sleep 1; picture 2-silent
# A player that starts and stops is noticed without asking by the clock.
made_up_player
"$XT" sleep 2 still; picture 3-started
# The buttons of the player: pause.
"$XT" click 422 154 sleep 1.5 move 100 800; picture 4-paused
cat "$T/player.log"
# Tasks: add a line, tick the first and remove the finished ones.
"$XT" click 790 234 sleep .5 type "feed the cat" key Return sleep 1; picture 5-added
"$XT" click 710 75 sleep 1 move 100 800; picture 6-ticked
cat "$config/tasks.json"; echo
"$XT" click 802 203 sleep 1 move 100 800; picture 7-finished-gone
cat "$config/tasks.json"; echo
"$XT" rclick 100 300 sleep .6; picture 8-menu
"$XT" click 150 577 sleep 1 move 100 800; picture 9-edit
kill $app; wait $app 2>/dev/null
grep -i panic "$T/shell.log"
