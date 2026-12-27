# The tray icons of older apps under our own window manager.
size
windows=$S/../../window-manager/target/debug/wiz-windows
env LD_LIBRARY_PATH="${LABWC_ROOT:-}/usr/lib/$(uname -m)-linux-gnu" "$windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH "$BIN" >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env -u WAYLAND_DISPLAY "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
picture() { "$XT" still shot "$T/old_tray_session-$1.png"; }
sleep 4
inner python3 -I "$T/tray_old.py" gtk later f2a33c >"$T/later.log" 2>&1 &
sleep 1
inner python3 -I "$T/tray_old.py" plain e0527a >"$T/plain.log" 2>&1 &
sleep 2
"$XT" click ${ARROW:-1198 875} sleep 1.2; picture 1-panel
"$XT" click 1318 442 sleep .8; picture 2-after-click
"$XT" click ${ARROW:-1198 875} sleep 1.2 rclick 1122 442 sleep 1; picture 3-menu
"$XT" click ${CHOICE:-1152 476} sleep .8; picture 4-chosen
tail -n 20 "$T/later.log" "$T/plain.log"
grep -i "panic\|error" "$T/windows.log"
