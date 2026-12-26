# The windows that only our own session has, read as a screen reader reads
# them: the switcher, the menu of a window header, and Settings, also after it
# was closed. One .tree file each. Run with LIMIT=150.
size
windows=$S/../../window-manager/target/debug/wiz-windows
source "$T/a11y.sh"
env LD_LIBRARY_PATH="${LABWC_ROOT:+$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu}" "$windows" --window "$SIZE" -- "$BIN" >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
read_tree() { "$XT" still 3; "$S/access.py" tree 2>>"$T/access.err" | cut -f1-3 >"$T/$1.tree"; }
sleep 4
for n in One Two; do
    inner env LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" \
        "$LABWC_ROOT/usr/bin/foot" --title "$n" sh -c 'exec cat' >"$T/foot-$n.log" 2>&1 &
    sleep 1.5
done
"$XT" focus; "$XT" still
"$XT" down Alt_L key Tab sleep 1.2; read_tree switcher
"$XT" up Alt_L sleep .8
"$XT" key Alt_L+space sleep 1.2; read_tree menu
"$XT" key Escape sleep .8
inner "$BIN" --settings about; sleep 3; "$XT" still; read_tree settings
"$XT" key Alt_L+F4 sleep 1.5
inner "$BIN" --settings mouse; sleep 3; read_tree again
"$XT" key Alt_L+F4 sleep 1
"$XT" down Alt_L key Tab sleep 1.2; read_tree switcher-again; "$XT" up Alt_L sleep .8
wc -l "$T"/*.tree
grep -i panic "$T/windows.log"
