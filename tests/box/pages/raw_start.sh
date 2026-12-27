# Start opened, with all apps, and closed again.
window_manager
picture() { "$XT" move 1100 200 still shot "$T/start-$1.png"; }
desktop
"$XT" click 514 875 sleep .4; picture 1
"$XT" key Escape sleep .4; picture 2
grep -i panic "$T/shell.log"
