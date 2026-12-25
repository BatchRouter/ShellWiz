# A taskbar that always crashes: it comes back twice, then in safe mode, and is
# then left alone while the panel returns. Then the same in a session of our own.
window_manager
source "$T/keeper.sh"
export SHELLWIZ_CRASH=taskbar:3000
"$BIN" >"$T/shell.log" 2>&1 &
keeper=$!
seen=
for _ in $(seq 150); do
    if [ -z "$seen" ] && xwininfo -name "Safe mode" 2>/dev/null | grep -q IsViewable; then
        "$XT" sleep .8 shot "$T/crash_loop-1-safe.png"
        seen=1
    fi
    kill -0 "$keeper" 2>/dev/null || break
    sleep .2
done
sleep 1
echo "safe mode message seen: ${seen:-no}"
echo "keeper: $(kill -0 "$keeper" 2>/dev/null && echo "NOT OK, alive" || echo OK, gone)"
echo "left running: $(ps -e -o args= | awk -v bin="$BIN" '$1 == bin' | wc -l)"
panel
"$XT" still shot "$T/crash_loop-2-end.png"
cat "$HOME/.local/state/ShellWiz/ShellWiz.log"
rm -f "$HOME/.local/state/ShellWiz/ShellWiz.log" "$XDG_RUNTIME_DIR"/shellwiz/*.crashes
# A session of our own, where nothing can be shown but the way out.
SHELLWIZ_CRASH=taskbar:300 "$BIN" --session >"$T/session.log" 2>&1 &
keeper=$!
for _ in $(seq 100); do
    xwininfo -root -tree 2>/dev/null | grep -q '"zenity"' && break
    sleep .2
done
"$XT" sleep 1 still shot "$T/crash_loop-3-way-out.png"
cat "$HOME/.local/state/ShellWiz/ShellWiz.log"
for child in $(pgrep -P "$keeper"); do kill "$child"; done
kill -9 "$keeper"
