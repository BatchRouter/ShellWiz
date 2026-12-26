# Events in the calendar: from a made-up calendar service, then from a file
# where there is no service, then with neither. With the reminder on.
window_manager
picture() { "$XT" still shot "$T/events-$1.png"; }
kept=$XDG_CONFIG_HOME/ShellWiz
mkdir -p "$kept"
: >"$T/calls"
python3 -I "$T/eds_mock.py" "$T/calls" >"$T/eds.log" 2>&1 &
mock=$!
for _ in $(seq 50); do grep -q ready "$T/calls" && break; sleep .1; done
printf '{"files":[],"remind":true}' >"$kept/calendar.json"
desktop
app=$!
"$XT" sleep 2; picture 1-reminder
"$XT" click 1356 875 sleep 2; picture 2-service
"$BIN" --settings clock; sleep 1.5
eval "$(xwininfo -name Settings 2>/dev/null |
    awk '/Absolute upper-left X/{print "WX="$NF} /Absolute upper-left Y/{print "WY="$NF}')"
"$XT" move $((WX + 600)) $((WY + 400)) wheel 8 sleep 1; picture 3-settings
kill $app $mock; wait $app $mock 2>/dev/null
# Without the service: the chosen file, and one that is gone.
day() { date -d "$1 day" +%Y%m%d; }
cat >"$HOME/made-up.ics" <<ICS
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:a
SUMMARY:Water the plants
DTSTART:$(day -3)T180000
RRULE:FREQ=DAILY
END:VEVENT
END:VCALENDAR
ICS
printf '{"files":["%s","%s/none.ics"]}' "$HOME/made-up.ics" "$HOME" >"$kept/calendar.json"
desktop
app=$!
"$XT" click 1356 875 sleep 2; picture 4-file
kill $app; wait $app 2>/dev/null
rm "$kept/calendar.json"
desktop
app=$!
"$XT" click 1356 875 sleep 2; picture 5-nothing
echo "calls:"; cat "$T/calls"
grep -i panic "$T/shell.log"
echo "words of events in the log:"
cat "$T/shell.log" "$XDG_STATE_HOME" "$HOME/.local/state/ShellWiz/"* 2>/dev/null | grep -c -E "Standup|Dentist|Water the"
