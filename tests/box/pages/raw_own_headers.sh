# Shows the headers of our own windows next to each other.
window_manager
"$BIN" >"$T/shell.log" 2>&1 &
"$XT" sleep 2 still
"$BIN" --settings about
"$XT" sleep 1 still drag 720 85 520 60 still
"$BIN" --files "$HOME" >"$T/files.log" 2>&1 &
"$XT" sleep 1.5 still move 10 700 still shot "$T/own_headers-1.png"
xwininfo -root -tree | grep -E '^ +0x' | grep -iE 'settings|file' | cut -c1-120
