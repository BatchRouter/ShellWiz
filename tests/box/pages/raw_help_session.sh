# The pictures of the help that need our own window manager: going through the
# windows and seeing all of them.
size
source "$T/help_shared.sh"
saved ''
windows=$S/../../window-manager/target/debug/wiz-windows
env LD_LIBRARY_PATH="${LABWC_ROOT:+$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu}" \
    "$windows" --window "$SIZE" -- "$BIN" >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
terminal() {
    inner env LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" \
        "$LABWC_ROOT/usr/bin/foot" --title "$1" sh -c 'echo "$1"; exec cat' sh "$2" >>"$T/foot.log" 2>&1 &
    sleep 1.5
}
sleep 4
terminal "Shopping list" "Bread, tea, two lemons"
terminal "Travel plan" "Train at 8, ferry at noon"
inner env GDK_BACKEND=wayland gnome-calculator >"$T/calculator.log" 2>&1 &
sleep 3
"$XT" focus
"$XT" down Alt_L sleep .2 key Tab sleep 1.5
keep switcher 800
"$XT" up Alt_L sleep 1
"$XT" down Super_L sleep .2 key Tab sleep .3 up Super_L sleep 1.5
keep overview 800
"$XT" key Escape sleep .5
ls "$T/help"
grep -i panic "$T/windows.log"
