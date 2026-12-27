# The weather widget with data from hours ago, its edit mode, Fahrenheit and the
# switch of the Privacy page. The service is a made-up program.
window_manager
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME/ShellWiz" "$T/bin-weather"
config=$XDG_CONFIG_HOME/ShellWiz
picture() { "$XT" still shot "$T/widgets_weather_old-$1.png"; }
export PATH=$T/bin-weather:$PATH
source "$T/widgets_made_up.sh"
made_up_weather
: >"$CALLS"
start() { desktop; app=$!; "$XT" move 100 800 sleep 1 still; }
stop() { kill $app; wait $app 2>/dev/null; }
printf '%s\n' '{"allowed": true, "place": {"name": "Stockholm", "zone": "Europe/Stockholm", "lat": 59.33, "lon": 18.05}, "unit": "region"}' >"$config/weather.json"
layout medium weather:400:100
touch "$T/no-network"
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
    layout medium weather:400:100
    start; "$XT" sleep 2 still; picture "after-$hours-hours"; stop
done
old 3
layout small weather:400:100
start; picture after-3-hours-small; stop
rm "$T/no-network"
# The edit mode: city, unit and, in the large size, who the weather is from.
for size in small large; do
    layout "$size" weather:400:200
    start
    "$XT" rclick 100 300 sleep .6 click 150 577 sleep 1.5 move 100 800; picture "edit-$size"
    stop
done
# Fahrenheit, and without animations.
gsettings set org.cinnamon.desktop.interface enable-animations false
sed -i 's/"unit": "[a-z]*"/"unit": "fahrenheit"/' "$config/weather.json"
rm "$config/weather-data.json"
layout large weather:400:100
start; "$XT" sleep 3 still; picture fahrenheit-still; stop
# The switch of the Privacy page takes the place and the data away.
start
"$BIN" --settings privacy; "$XT" sleep 4 still
"$XT" still shot "$T/widgets_weather_old-privacy.png"
eval "$(xwininfo -name Settings 2>/dev/null |
    awk '/Absolute upper-left X/{print "WX="$NF} /Absolute upper-left Y/{print "WY="$NF}')"
"$XT" click $((WX + ${SWITCH_X:-947})) $((WY + ${SWITCH_Y:-327})) sleep 1.5 still shot "$T/widgets_weather_old-off.png"
ls "$config"
cat "$config/weather.json"; echo
grep -i panic "$T/shell.log"
