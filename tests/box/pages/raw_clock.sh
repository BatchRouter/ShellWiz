# The choices of the clock, in the bar and on its page.
window_manager
bar() { "$XT" move 700 300 still shot "$T/clock-$1.png"; }
chosen() { echo "{\"appearance\": {$1}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; "$XT" sleep 2; }
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
export TZ=Europe/Stockholm
desktop
bar 1-plain
chosen '"clock_seconds": true, "week_number": true, "second_zone": "Asia/Tokyo"'; bar 2-all
chosen '"clock_12h": true, "show_weekday": false, "second_zone": "America/Argentina/Buenos_Aires"'; bar 3-twelve
chosen '"bar_size": "Compact", "clock_seconds": true, "second_zone": "Asia/Tokyo"'; bar 4-compact
chosen '"date_style": "Dots", "show_weekday": false'; bar 5-dots
chosen '"date_style": "Own", "date_own": "dddd d MMMM"'; bar 6-own
"$BIN" --settings clock; "$XT" sleep 1.5; bar 7-settings
grep -i panic "$T/shell.log"
