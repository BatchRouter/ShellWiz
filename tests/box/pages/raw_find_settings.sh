# What the search in Start finds of the settings, and where that opens.
window_manager
picture() { "$XT" move 1100 200 still shot "$T/find-$1.png"; }
desktop
sleep 2
"$XT" click 514 875 sleep .4 type display sleep .8; picture 1
"$XT" key Return sleep 2.5; picture 2
grep -i panic "$T/shell.log"
