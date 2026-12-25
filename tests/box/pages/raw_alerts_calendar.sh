# Week numbers and other cities: chosen on the page of the clock and shown in
# the calendar. The weeks follow the region, here first a Swedish one.
window_manager
picture() { "$XT" still shot "$T/alerts_calendar-$1.png"; }
# Where the switches are in the window.
SWITCH_X=947 SWITCHES="413 453"
export LC_TIME=sv_SE.UTF-8
desktop
app=$!
"$XT" click 1356 875 sleep 1; picture 1-plain
"$XT" key Escape sleep .5
"$BIN" --settings clock; sleep 1.5
eval "$(xwininfo -name Settings 2>/dev/null |
    awk '/Absolute upper-left X/{print "WX="$NF} /Absolute upper-left Y/{print "WY="$NF}')"
"$XT" move $((WX + 600)) $((WY + 400)) wheel 5 sleep 1; picture 2-page
# The two switches of the calendar card.
for y in $SWITCHES; do "$XT" click $((WX + SWITCH_X)) $((WY + y)) sleep .8; done
picture 3-chosen
kill $app; wait $app 2>/dev/null
desktop
app=$!
"$XT" click 1356 875 sleep 2; picture 4-calendar
"$XT" key Escape sleep .5
kill $app; wait $app 2>/dev/null
export LC_TIME=en_US.UTF-8
desktop
"$XT" click 1356 875 sleep 2; picture 5-american
grep -i panic "$T/shell.log"
