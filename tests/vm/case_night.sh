# Night light of the window manager on a real display of the kernel: the gamma
# table is read back before, while it is on, and after the window manager ends.
"$windows" >"$T/windows.txt" 2>&1 &
pid=$!
for _ in $(seq 600); do grep -q "^WIZ_WINDOWS=" "$T/windows.txt" && break; sleep .2; done
WIZ_WINDOWS=$(sed -n 's/^WIZ_WINDOWS=//p' "$T/windows.txt")
export WIZ_WINDOWS
table() { python3 -I "$root/tests/vm/gamma.py"; }
sleep 5
before=$(table)
# The same two times are the whole day. The answer names who cannot do it.
python3 -I - >"$T/answer.txt" <<'PY' &
import json, os, socket, time
link = socket.socket(socket.AF_UNIX)
link.connect(os.environ["WIZ_WINDOWS"])
night = {"do": "night", "on": True, "sunset": False, "from": 0, "until": 0, "warmth": 3000}
link.sendall((json.dumps(night) + "\n").encode())
for line in link.makefile("r"):
    if json.loads(line)["is"] == "tint":
        print(line.strip(), flush=True)
        break
time.sleep(30)
PY
sleep 8
on=$(table)
kill $pid
sleep 3
after=$(table)
echo "answer: $(cat "$T/answer.txt")"
echo "before: $before"
echo "on:     $on"
echo "after:  $after"
if [ -z "$before" ]; then
    echo "NOT OK: the table could not be read"
elif [ "$before" = none ]; then
    echo "This display has no gamma table."
    grep -q '"unable":\["' "$T/answer.txt" && echo "OK: the window manager says so" ||
        echo "NOT OK: the window manager does not say that it cannot"
else
    read -r red green blue <<<"$on"
    [ "${blue:-0}" -lt "${green:-0}" ] && [ "${green:-0}" -lt "${red:-0}" ] &&
        echo "OK: the table is warm" || echo "NOT OK: the table is not warm"
    [ "$after" = "$before" ] && echo "OK: the table came back" || echo "NOT OK: the table stayed"
fi
ready done
