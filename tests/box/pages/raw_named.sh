# Settings and actions by name: from search, and from the command line.
window_manager
picture() { "$XT" move 1100 200 still shot "$T/named-$1.png"; }
desktop
"$XT" click 514 875 sleep .4 type wifi sleep .3; picture 1
# Enter alone must not restart the computer, so Start stays open.
"$XT" key Escape sleep .2 key Escape sleep .3 click 514 875 sleep .3 type reboot sleep .3 key Return sleep .3; picture 2
"$XT" key Escape sleep .2 key Escape sleep .3
"$BIN" --do calendar; "$XT" sleep .4; picture 3
"$BIN" --do nothing 2>&1 | head -1
grep -i panic "$T/shell.log"
