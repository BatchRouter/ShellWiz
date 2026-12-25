# The sign-in screen of LoginWiz in our own window manager, with a pretend login
# service: a wrong password, another person, a typed name, the keyboard only,
# and the right password. The desktop starts once both programs have ended.
size
windows=$S/../../window-manager/target/debug/wiz-windows
greeter=$S/../../target/loginwiz/target/debug/wiz-greeter
export GREETD_SOCK=$XDG_RUNTIME_DIR/greetd.sock
python3 -I "$T/pretend_greetd.py" "$GREETD_SOCK" >"$T/greetd.txt" 2>&1 &
picture() { "$XT" still shot "$T/sign_in-$1.png"; }
right=${SIZE%x*} bottom=${SIZE#*x}
# An unpacked labwc brings the library that the window manager needs. The
# sign-in screen uses what the computer has.
env LD_LIBRARY_PATH="${LABWC_ROOT:+$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu}" \
    "$windows" --window "$SIZE" -- env -u LD_LIBRARY_PATH "$greeter" >"$T/windows.log" 2>&1 &
session=$!
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
grep -q "^DISPLAY=" "$T/windows.log" || { echo "NOT OK: no window manager"; cat "$T/windows.log"; exit; }
"$XT" move 700 300 sleep 3 focus; picture 1-ready
"$XT" type wrong sleep .5; picture 2-typing
"$XT" key Return sleep 1; picture 3-wrong
"$XT" key Down sleep .7; picture 4-next-person
# The arrow beside the name.
"$XT" click $((right / 2 + 133)) $((bottom * 62 / 100 - 50)) sleep .7; picture 5-arrow
"$XT" key Up key Up sleep .5 type ada key Return sleep 1; picture 6-typed-name
"$XT" key Tab key Tab key Tab sleep .5; picture 7-tab
"$XT" key Tab sleep .5; picture 8-tab-again
"$XT" move $((right - 60)) $((bottom - 41)) sleep .5; picture 9-mouse
"$XT" key Escape type "abc 123" sleep .5; picture 10-right
"$XT" key Return
for _ in $(seq 50); do kill -0 $session 2>/dev/null || break; sleep .1; done
if kill -0 $session 2>/dev/null; then echo "NOT OK: it still runs"; else
    wait $session; echo "OK: it ended with $?"
fi
echo "--- asked"; cat "$T/greetd.txt"; echo "--- window manager"; cat "$T/windows.log"
