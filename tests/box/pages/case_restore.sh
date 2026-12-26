scroll() { python3 -I "$T/scroll.py" $((WX + 700)) $((WY + 400)) "$1"; sleep .8; }
search backup; sleep 1.5
at 390 199 2; shot 1-list
at 816 244 1; shot 2-question
# Too little on the battery.
at 943 385 .5; at 296 431 2; shot 3-battery
echo 80 > /tmp/restore-root/battery
touch /tmp/restore-root/refuse
at 816 265 1; at 943 406 .5; at 296 452 2; shot 4-password
rm /tmp/restore-root/refuse; touch /tmp/restore-root/fail
at 816 269 1; at 943 410 .5; at 296 456 .5
# Not waiting for a still screen, because the wheel turns.
"$XT" sleep 1 shot "$T/$PAGE-5-going.png"
sleep 6; shot 6-failed
