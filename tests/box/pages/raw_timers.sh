# Timers, alarms and the stopwatch. One timer and one alarm passed while the
# taskbar was off, and one timer ends a few seconds after it has started.
window_manager
# Where the buttons are on a screen of 1440x900.
SNOOZE="1205 815" TIMER_TAB="1133 774" FIVE="1112 738" ALARM_TAB="1226 672" TIME_FIELD="1118 738" NAME_FIELD="1225 738"
MONDAY="1109 775" ADD="1330 738" WATCH_TAB="1335 615" WATCH_START="1120 760" WATCH_LAP="1200 760"
picture() { "$XT" still 2 shot "$T/timers-$1.png"; }
kept=$XDG_CONFIG_HOME/ShellWiz
mkdir -p "$kept" "$T/fake"
# The sound is only written down.
printf '#!/bin/sh\necho "$(basename $0) $(basename $1)" >>"%s"\nsleep 2\n' "$T/calls" >"$T/fake/pw-play"
chmod +x "$T/fake/pw-play"
export PATH=$T/fake:$PATH
: >"$T/calls"
seed() {
    python3 -I - "$kept/timers.json" <<'PY'
import json, sys, time, calendar
now = int(time.time())
local = calendar.timegm(time.localtime(now))
json.dump({"timers": [
    {"id": 1, "name": "Tea", "minutes": 3, "ends": now - 3600},
    {"id": 2, "name": "Eggs", "minutes": 7, "ends": now + 9}],
  "alarms": [{"id": 3, "name": "Call home", "at": (local - 7200) % 86400 // 60, "days": 0,
    "on": True, "next": local - 7200, "missed": None}],
  "last_id": 3}, open(sys.argv[1], "w"))
PY
}
seed
desktop
app=$!
"$XT" sleep 1; picture 1-passed
"$XT" sleep 9; picture 2-ringing
echo "kept after ringing:"; cat "$kept/timers.json"; echo
# Snooze is the second button of the newest pop-up.
"$XT" click $SNOOZE sleep 2; picture 3-snoozed
echo "kept after snooze:"; cat "$kept/timers.json"; echo
# The two notices of what passed are closed.
"$XT" click 1398 764 sleep 1 click 1398 764 sleep 1
"$XT" click 1356 875 sleep 1.5; picture 4-calendar
"$XT" click $TIMER_TAB sleep 1; picture 5-timer
"$XT" click $FIVE sleep 1.5; picture 6-two-running
"$XT" click $ALARM_TAB sleep 1; picture 7-alarm
"$XT" click $TIME_FIELD type 07:30 click $NAME_FIELD type Gym click $MONDAY click $ADD sleep 1.5; picture 8-added
"$XT" click $WATCH_TAB sleep 1 click $WATCH_START sleep 2 click $WATCH_LAP sleep 1; picture 9-stopwatch
"$XT" key Escape sleep 1; picture 10-sign
"$XT" click 610 875 sleep 1 type "timer 10" sleep 1.5; picture 11-search
"$XT" key Return sleep 1.5; picture 12-started
echo "kept at the end:"; cat "$kept/timers.json"; echo
kill $app; wait $app 2>/dev/null
# Again with animations off: what was kept comes back.
gsettings set org.cinnamon.desktop.interface enable-animations false
desktop
"$XT" sleep 1 click 1356 875 sleep 1.5; picture 13-restarted
echo "calls:"; sort "$T/calls" | uniq -c
grep -i panic "$T/shell.log"
