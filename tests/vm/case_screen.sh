# The window manager on a real screen, with a terminal and an old X11 app.
"$windows" >"$T/windows.txt" 2>&1 &
for _ in $(seq 600); do grep -q "^DISPLAY=" "$T/windows.txt" && break; sleep .2; done
WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.txt")
DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.txt")
export WAYLAND_DISPLAY DISPLAY
ready empty
xeyes &
sleep 12
ready app
wait %1
