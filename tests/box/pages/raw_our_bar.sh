# The taskbar and the launcher in our own window manager: Start, a number key,
# a taskbar that hides, and the launcher in the middle.
size
windows=$S/../../window-manager/target/debug/wiz-windows
picture() { "$XT" still shot "$T/our_bar-$1.png"; }
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/$log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/$log")" "$@"
}
begin() {
    log=windows-$1.log
    mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
    echo "{\"appearance\": {$2}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
    "$windows" --window "$SIZE" -- "$BIN" >"$T/$log" 2>&1 &
    session=$!
    for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/$log" && break; sleep .1; done
    "$XT" move 700 300 sleep 4
    inner env LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" \
        "$LABWC_ROOT/usr/bin/foot" --title "Terminal" sh -c 'echo Hello; exec cat' >"$T/foot.log" 2>&1 &
    sleep 1.5
    "$XT" focus
}
finish() { kill $session; wait $session 2>/dev/null; }
begin plain ""
"$XT" key Super_L sleep 1; picture 1-start
"$XT" key Escape sleep .5; picture 2-closed
finish
begin hides '"hide_bar": "Covered"'
picture 3-free
WIZ_WINDOWS=$(sed -n 's/^WIZ_WINDOWS=//p' "$T/$log")
export WIZ_WINDOWS
# shellcheck disable=SC2046
"$XT" dclick $("$S/desk.py" at Terminal header) sleep 1.5; picture 4-maximized
"$XT" move 700 899 sleep 1; picture 5-at-the-edge
"$XT" move 700 300 sleep 1.2; picture 6-gone-again
"$XT" key Super_L sleep 1; picture 7-start-over-it
"$XT" key Escape sleep 1
finish
begin launcher '"launcher": "Middle", "bar_size": "Large"'
picture 8-large
"$XT" key Super_L sleep 1; picture 9-launcher
"$XT" type display sleep 1; picture 10-search
finish
for log in "$T"/windows-*.log; do echo "--- $log"; cat "$log"; done
