# The weather widget: the question, not now, yes, choosing a city and no network.
# The service is a made-up program.
window_manager
mkdir -p "$HOME/Desktop" "$HOME/pictures" "$XDG_CONFIG_HOME/ShellWiz" "$T/bin-weather"
config=$XDG_CONFIG_HOME/ShellWiz
picture() { "$XT" still shot "$T/widgets_weather-$1.png"; }
export PATH=$T/bin-weather:$PATH
source "$T/widgets_made_up.sh"
made_up_weather
: >"$CALLS"
start() { desktop; app=$!; "$XT" move 100 800 sleep 2 still; }
stop() { kill $app; wait $app 2>/dev/null; }
for size in small large medium; do
    layout "$size" weather:400:100
    start; picture "1-question-$size"; stop
done
echo "asked before a yes: $(wc -l <"$CALLS")"
start
# Not now, then turn on again and allow.
"$XT" click 576 277 sleep 1.5 move 100 800; picture 2-not-now
cat "$config/weather.json"; echo
"$XT" click 522 275 sleep 1.5 move 100 800; picture 3-asked-again
"$XT" click 468 277 sleep 1.5 move 100 800; picture 4-choose
"$XT" click 500 156 sleep .5 type "stock" sleep 1; picture 5-found
"$XT" key Return sleep 3 move 100 800; picture 6-forecast
cat "$config/weather.json"; echo
echo "asked:"; cat "$CALLS"
stop
# Started again within half an hour: nothing is asked.
: >"$CALLS"
start; picture 7-again; stop
echo "asked again: $(wc -l <"$CALLS")"
# No network and nothing kept.
touch "$T/no-network"
rm "$config/weather-data.json"
start; "$XT" sleep 2 still; picture 8-no-network; stop
grep -i panic "$T/shell.log"
