# Shows the headers of our own windows next to each other.
window_manager
"$BIN" >"$T/shell.log" 2>&1 &
sleep 3
"$BIN" --settings about
sleep 1.5
"$XT" drag 720 85 520 60 sleep .4
"$BIN" --files "$HOME" >"$T/files.log" 2>&1 &
sleep 3
"$XT" move 10 700 sleep .3 shot "$T/own_headers-1.png"
xwininfo -root -tree | grep -E '^ +0x' | grep -iE 'settings|file' | cut -c1-120
