# Kills the taskbar in the session with our own window manager. It comes back,
# and the app of the sign-in is not started a second time.
windows=${WINDOWS:-$S/../../window-manager/target/debug/wiz-windows}
[ -x "$windows" ] || { echo "Build window-manager first"; return; }
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
count=$T/crash_session.count
: >"$count"
printf '[Desktop Entry]\nType=Application\nName=Counted\nExec=sh -c "echo started >>%s"\n' "$count" \
    >"$XDG_CONFIG_HOME/autostart/counted.desktop"
LD_LIBRARY_PATH=$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu "$windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH "$BIN" --session >"$T/shell.log" 2>&1 &
# The keeper is the oldest, and the taskbar is its only copy.
keeper() { pgrep -fxo "$BIN --session"; }
taskbar() { pgrep -P "$(keeper)" -fx "$BIN --session"; }
for _ in $(seq 100); do [ -s "$count" ] && break; sleep .2; done
echo "started at the sign-in: $(wc -l <"$count")"
sleep 2
old=$(taskbar)
"$XT" still shot "$T/crash_session-1-before.png"
kill -9 "$old"
for _ in $(seq 100); do new=$(taskbar); [ -n "$new" ] && [ "$new" != "$old" ] && break; sleep .1; done
sleep 6
"$XT" still shot "$T/crash_session-2-after.png"
if [ -n "$new" ] && [ "$new" != "$old" ]; then echo "OK: the taskbar is back"; else echo "NOT OK: no new taskbar"; fi
if [ "$(wc -l <"$count")" = 1 ]; then echo "OK: the app of the sign-in started once"; else echo "NOT OK: it started $(wc -l <"$count") times"; fi
grep -i panic "$T/shell.log"
