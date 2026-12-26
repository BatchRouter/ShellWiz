# The weather widget: the question, not now, yes, choosing a city, no network,
# old data and the switch of the Privacy page. The service is a made-up program.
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
# The last data with its time, after three hours and after seven.
old() {
    python3 -I - "$config/weather-data.json" "$1" <<'PY'
import json, sys, time
now = int(time.time())
then = now - int(sys.argv[2]) * 3600
hours = [{"time": now // 3600 * 3600 + h * 3600, "temperature": h % 7, "symbol": "cloudy"} for h in range(-8, 60)]
json.dump([{"lat": "59.33", "lon": "18.05", "asked": then, "answered": then, "expires": then, "hours": hours}],
          open(sys.argv[1], "w"))
PY
}
for hours in 3 7; do
    old $hours
    start; "$XT" sleep 2 still; picture "9-after-$hours-hours"; stop
done
rm "$T/no-network"
# The edit mode: city, unit and, in the large size, who the weather is from.
for size in small large; do
    layout "$size" weather:400:200
    start
    "$XT" rclick 100 300 sleep .6 click 150 577 sleep 1.5 move 100 800; picture "10-edit-$size"
    stop
done
# Fahrenheit, and without animations.
gsettings set org.cinnamon.desktop.interface enable-animations false
sed -i 's/"unit": "[a-z]*"/"unit": "fahrenheit"/' "$config/weather.json"
rm "$config/weather-data.json"
layout large weather:400:100
start; "$XT" sleep 3 still; picture 11-fahrenheit-still; stop
# The switch of the Privacy page takes the place and the data away.
start
"$BIN" --settings privacy; "$XT" sleep 4 still
"$XT" still shot "$T/widgets_weather-12-privacy.png"
eval "$(xwininfo -name Settings 2>/dev/null |
    awk '/Absolute upper-left X/{print "WX="$NF} /Absolute upper-left Y/{print "WY="$NF}')"
"$XT" click $((WX + ${SWITCH_X:-947})) $((WY + ${SWITCH_Y:-327})) sleep 1.5 still shot "$T/widgets_weather-13-off.png"
ls "$config"
cat "$config/weather.json"; echo
grep -i panic "$T/shell.log"
