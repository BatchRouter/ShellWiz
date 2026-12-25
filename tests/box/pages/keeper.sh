# What the cases of coming back after a crash have in common.
python3 -I "$T/mock_panel.py" "$T/panel.txt" >"$T/panel.log" 2>&1 &
sleep .5
# kept PARENT: the taskbar that the keeper waits for.
kept() {
    local child
    for child in $(pgrep -P "$1"); do
        tr '\0' ' ' <"/proc/$child/cmdline" 2>/dev/null |
            grep -qE -- '--panel-guard|--safe-notice' || { echo "$child"; return; }
    done
}
# owner NAME: the process that shows the window with this name.
owner() { xprop -name "$1" _NET_WM_PID 2>/dev/null | awk '{print $3}'; }
panel() { echo "panel asked: $(awk '{print $2}' "$T/panel.txt" 2>/dev/null | uniq -c | tr -d '\n')"; }
