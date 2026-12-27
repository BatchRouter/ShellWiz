# Our own window manager, inside of a window: a terminal for the new way of
# drawing (Wayland), an old X11 app, and an app that draws its own header.
size
windows=$S/../../window-manager/target/debug/wiz-windows
env LD_LIBRARY_PATH="${LABWC_ROOT:+$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu}" "$windows" --window "$SIZE" >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
picture() { "$XT" still shot "$T/wm-$1.png"; }
foot=$LABWC_ROOT/usr/bin/foot
inner env LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" \
    "$foot" --title "Terminal" sh -c 'echo Hello; exec cat' >"$T/foot.log" 2>&1 &
sleep 1.5
picture 1-terminal
inner xeyes >"$T/xeyes.log" 2>&1 &
sleep 1
picture 2-old-app
inner env GDK_BACKEND=wayland gnome-calculator >"$T/calculator.log" 2>&1 &
sleep 3
picture 3-own-header
"$XT" focus
[ -f "$T/window_manager_steps.sh" ] && source "$T/window_manager_steps.sh"
echo "--- window manager"
cat "$T/windows.log"
