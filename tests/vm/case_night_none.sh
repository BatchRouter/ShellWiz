# Night light on the virtual screen, which has no gamma table: the window
# manager says so, and nothing else fails.
"$windows" >"$T/windows.txt" 2>&1 &
pid=$!
for _ in $(seq 600); do grep -q "^WIZ_WINDOWS=" "$T/windows.txt" && break; sleep .2; done
WIZ_WINDOWS=$(sed -n 's/^WIZ_WINDOWS=//p' "$T/windows.txt")
export WIZ_WINDOWS
sleep 5
answer=$(timeout 20 python3 -I "$root/tests/vm/night_link.py" night)
echo "answer: $answer"
echo "table: $(python3 -I "$root/tests/vm/gamma.py")"
kill $pid
[ "$(python3 -I "$root/tests/vm/gamma.py")" = none ] && grep -q '"unable":\["' <<<"$answer" &&
    echo "OK: a display without a gamma table is named" ||
    echo "NOT OK: the window manager does not say that it cannot"
ready done
