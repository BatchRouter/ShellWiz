# Two windows: the preview over the taskbar and the menu of an app.
window_manager
picture() { still=${2:-still}; "$XT" $still shot "$T/windows-$1.png"; }
desktop
"$BIN" --settings about; "$XT" sleep 1 still
"$BIN" --files "$HOME" >"$T/files.log" 2>&1 & "$XT" sleep 1.5 still
picture 1
"$XT" move 910 850 sleep .1 move 922 873 sleep .1 move 924 875 sleep 1.5; picture 2
"$XT" move 700 300 sleep .8 rclick 924 875 sleep .4; picture 3
grep -i panic "$T/shell.log"
