# screen: vkms
# Night light of the window manager on a display of the kernel that has a gamma
# table. It is read back while night light is on, while another program holds
# the display, after the window manager was killed and after it ended.
start() {
    "$windows" >"$T/windows.txt" 2>&1 &
    pid=$!
    for _ in $(seq 600); do grep -q "^WIZ_WINDOWS=" "$T/windows.txt" && break; sleep .2; done
    WIZ_WINDOWS=$(sed -n 's/^WIZ_WINDOWS=//p' "$T/windows.txt")
    WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.txt")
    export WIZ_WINDOWS WAYLAND_DISPLAY
    sleep 8
}
table() { python3 -I "$root/tests/vm/gamma.py"; }
say() { timeout 20 python3 -I "$root/tests/vm/night_link.py" "$1"; }
# check WHAT READ WANTED
check() {
    if [ "$2" = "$3" ]; then echo "OK: $1 ($2)"; else echo "NOT OK: $1 ($2, not $3)"; fi
}
start
profile=$(table)
echo "profile: $profile"
echo "answer: $(say night)"
sleep 3
warm=$(table)
read -r red green blue <<<"$warm"
[ "${blue:-0}" -lt "${green:-0}" ] && [ "${green:-0}" -lt "${red:-0}" ] &&
    echo "OK: the table is warm while on ($warm)" || echo "NOT OK: the table is not warm ($warm)"
timeout 30 python3 -I "$root/tests/vm/gamma_tool.py" 6 >"$T/tool.txt" 2>&1 &
tool=$!
sleep 3
check "a program that holds the display wins" "$(table)" "32640 32640 32640"
wait $tool
cat "$T/tool.txt"
sleep 2
check "written again after that program let go" "$(table)" "$warm"
kill -9 $pid
sleep 3
check "a killed window manager leaves its tint" "$(table)" "$warm"
start
check "the next start takes the tint off" "$(table)" "$profile"
say night >/dev/null
sleep 3
check "warm once and not twice after that start" "$(table)" "$warm"
say sign_out
for _ in $(seq 50); do kill -0 $pid 2>/dev/null || break; sleep .2; done
kill -0 $pid 2>/dev/null && echo "NOT OK: the window manager did not end"
sleep 2
check "the profile's own table is back after the end" "$(table)" "$profile"
cat "$T/windows.txt"
ready done
