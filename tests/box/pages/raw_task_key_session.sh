# Ctrl+Shift+Esc in our own window manager opens a made-up TaskWiz, once for
# each press, also while an app has the keyboard.
size
windows=$S/../../window-manager/target/debug/wiz-windows
libraries="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu"
apps=$XDG_DATA_HOME/applications
mkdir -p "$T/fakes" "$apps" "$XDG_CONFIG_HOME/autostart"
printf '[Desktop Entry]\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/mintwelcome.desktop"
printf '#!/bin/sh\necho "TaskWiz" >>/tmp/box/started\n' >"$T/fakes/made-up"
chmod +x "$T/fakes/made-up"
printf '[Desktop Entry]\nType=Application\nName=TaskWiz\nExec=%s/fakes/made-up\n' "$T" >"$apps/TaskWiz.desktop"
LD_LIBRARY_PATH=$libraries "$windows" --window "$SIZE" -- env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
sleep 4
env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" LD_LIBRARY_PATH="$libraries" \
    "$LABWC_ROOT/usr/bin/foot" sh -c 'cat >/tmp/box/typed' >"$T/foot.log" 2>&1 &
sleep 1.5
"$XT" focus key a key Control_L+Shift_L+Escape sleep 1.5 key Control_L+Shift_L+Escape sleep 1.5
"$XT" still 3 shot "$T/task_key_session.png"
count=$(grep -c TaskWiz "$T/started" 2>/dev/null)
[ "$count" = 2 ] && echo "OK: the task manager was opened twice" || echo "NOT OK: it was opened ${count:-0} times"
