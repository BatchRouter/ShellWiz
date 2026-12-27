scroll(){ python3 -I $T/scroll.py $((WX+600)) $((WY+400)) $1; }
K=$XDG_CONFIG_HOME/glib-2.0/settings/keyfile; now(){ echo "== $1"; diff <(cat $T/$PAGE.key 2>/dev/null) $K | grep '^[<>]' | grep . | head -12; cp $K $T/$PAGE.key; }
cp $K $T/$PAGE.key 2>/dev/null
$BIN --settings mouse; sleep 1.2; at 860 195 .6; at 830 318 .6; now "acceleration: same at every speed"
$XT dclick $((WX+860)) $((WY+462)) sleep .4; shot 1; at 330 543 .5; shot 2; now "nothing"
$BIN --settings multitasking; sleep 1; scroll 60; sleep .4; at 944 238 .6; now "corner on"; shot 3
