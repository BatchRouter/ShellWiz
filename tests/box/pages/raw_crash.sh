# Kills the taskbar, the desktop and the taskbar with Settings open, one after
# another, and measures how long each takes to be back.
window_manager
source "$T/keeper.sh"
python3 -I "$S/windows.py" 1 .2 80 &
desktop
keeper=$!
picture() { "$XT" move 500 300 still shot "$T/crash-$1.png"; }
# back NAME WINDOW OLD: kills OLD and waits until another process shows WINDOW.
back() {
    local start new
    start=$(date +%s%N)
    kill -9 "$3"
    for _ in $(seq 200); do
        new=$(owner "$2")
        [ -n "$new" ] && [ "$new" != "$3" ] &&
            xwininfo -name "$2" 2>/dev/null | grep -q IsViewable && break
        sleep .05
    done
    if [ -n "$new" ] && [ "$new" != "$3" ]; then
        echo "OK $1 is back after $((($(date +%s%N) - start) / 1000000)) ms"
    else
        echo "NOT OK $1 did not come back"
    fi
    sleep 2.5
}
# Without the box's own first process, whose words also name the program.
processes() {
    echo "-- processes $1"
    ps -e -o pid=,ppid=,args= | awk -v bin="$BIN" '$3 == bin' | sed "s|$BIN|taskbar|"
}
"$BIN" --settings sound
sleep 2
picture 1-before
awk '/VmRSS|VmData/' "/proc/$keeper/status"
awk '/^Pss:|^Private/' "/proc/$keeper/smaps_rollup"
ticks() { awk '{print $14 + $15}' "/proc/$keeper/stat"; }
before=$(ticks)
sleep 4
echo "keeper used $(($(ticks) - before)) ticks in 4 seconds"
# A second start must not make a second taskbar.
timeout 10 "$BIN"
echo "second start ended with $?, processes without options: $(pgrep -fxc "$BIN") (keeper and taskbar)"
echo "page remembered: $(cat "$XDG_RUNTIME_DIR"/shellwiz/*.page)"
processes before
back taskbar "ShellWiz Taskbar" "$(kept "$keeper")"
start=$(date +%s%N)
for _ in $(seq 100); do
    xprop -name "ShellWiz Desktop" _NET_WM_OPAQUE_REGION 2>/dev/null | grep -q = && break
    sleep .1
done
echo "desktop drawn after the taskbar: $((($(date +%s%N) - start) / 1000000)) ms more"
processes after
"$XT" sleep 1
echo "settings open again: $(xwininfo -name Settings 2>/dev/null | grep -c IsViewable)"
picture 2-after-taskbar
back desktop "ShellWiz Desktop" "$(owner "ShellWiz Desktop")"
picture 3-after-desktop
"$BIN" --settings display
sleep 2
back "taskbar with settings" "ShellWiz Taskbar" "$(kept "$keeper")"
"$XT" sleep 1
picture 4-after-settings
echo "open app windows: $(xwininfo -root -tree | grep -c '"App 0"')"
panel
"$BIN" --exit
sleep 2
processes exited
echo "after exit: keeper $(kill -0 "$keeper" 2>/dev/null && echo alive || echo gone), taskbars $(processes left | grep -c taskbar)"
panel
cat "$HOME/.local/state/ShellWiz/ShellWiz.log"
grep -i panic "$T/shell.log"
