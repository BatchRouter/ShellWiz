# A single option, found in Start and shown on its page.
window_manager
picture() { "$XT" move 1100 860 sleep .1 shot "$T/option-$1.png"; }
desktop
"$XT" click 514 875 sleep 1.5 type night sleep .5; picture 1
"$XT" key Return sleep 1.2; picture 2
"$XT" sleep 2; picture 3
grep -i panic "$T/shell.log"
