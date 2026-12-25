# The time somewhere else, as an answer in Start.
window_manager
desktop
"$XT" sleep .5 key Super_L sleep .8 type "9:00 in tokyo" sleep .8 shot "$T/zones-1.png"
"$XT" click 980 274 sleep .4 type "time in san francisco" sleep .8 shot "$T/zones-2.png"
grep -i panic "$T/shell.log"
