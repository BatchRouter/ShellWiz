# A taskbar that always crashes: it comes back twice, then in safe mode, and is
# then left alone while the panel returns. Then the same in a session of our own.
window_manager
source "$T/keeper.sh"
export SHELLWIZ_CRASH=taskbar:3000
"$BIN" >"$T/shell.log" 2>&1 &
keeper=$!
# notice: waits for the message, as long as the keeper runs.
notice() {
    for _ in $(seq 100); do
        xwininfo -name "Safe mode" 2>/dev/null | grep -q IsViewable && return 0
        kill -0 "$keeper" 2>/dev/null || return 1
        sleep .2
    done
    return 1
}
gone() { for _ in $(seq 50); do xwininfo -name "Safe mode" >/dev/null 2>&1 || return; sleep .1; done; }
# First "Try again with everything", which forgets the crashes so far.
if notice; then
    "$XT" sleep .8 shot "$T/crash_loop-1-safe.png" click 322 187
    echo "safe mode message: shown"
    gone
fi
# Then "Open settings".
if notice; then
    "$XT" sleep .8 click 508 187
    echo "safe mode message: shown again"
    for _ in $(seq 20); do
        xwininfo -name Settings 2>/dev/null | grep -q IsViewable && echo "settings opened" && break
        sleep .1
    done
fi
for _ in $(seq 100); do
    kill -0 "$keeper" 2>/dev/null || break
    sleep .2
done
sleep 1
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
