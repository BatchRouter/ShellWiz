# The whole desktop with our own window manager: desktop, taskbar, Start and
# an app.
size
windows=$S/../../window-manager/target/debug/wiz-windows
"$windows" --window "$SIZE" -- "$BIN" >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
picture() { "$XT" still shot "$T/session-$1.png"; }
sleep 4
picture 1-desktop
inner env LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" \
    "$LABWC_ROOT/usr/bin/foot" --title "Terminal" sh -c 'echo Hello; exec cat' >"$T/foot.log" 2>&1 &
sleep 1.5
picture 2-app
"$XT" key Super_L sleep 1
picture 3-start
"$XT" key Escape sleep .5
picture 4-closed
echo "--- window manager"
cat "$T/windows.log"
