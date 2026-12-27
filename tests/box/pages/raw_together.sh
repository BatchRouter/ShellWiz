# Two windows put beside each other come back together, and one that was
# minimized by itself does not.
size
windows=$S/../../window-manager/target/debug/wiz-windows
picture() { "$XT" still shot "$T/together-$1.png"; }
"$windows" --window "$SIZE" >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
WIZ_WINDOWS=$(sed -n 's/^WIZ_WINDOWS=//p' "$T/windows.log")
export WIZ_WINDOWS
inner=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")
desk() { "$S/desk.py" "$@"; }
number() { desk list | grep "'$1'" | cut -d' ' -f1; }
choose() { desk ask "{\"do\": \"activate\", \"id\": $(number "$1")}"; sleep .4; }
for name in One Two Three; do
    env LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" "WAYLAND_DISPLAY=$inner" \
        "$LABWC_ROOT/usr/bin/foot" --title "$name" sh -c "echo $name; exec cat" 2>"$T/foot.log" &
    sleep .7
done
# shellcheck disable=SC2046
{
    choose One; "$XT" drag $(desk at One header) 0 400; desk is One left
    choose Two; "$XT" drag $(desk at Two header) 1439 400; desk is Two right
    choose Three; "$XT" dclick $(desk at Three header) sleep .4; desk is Three maximized
    picture 1-covered
    choose One; picture 2-both-are-back
    choose Three
    choose Two; picture 3-both-again
    "$XT" click $(desk at One minimize) sleep .5; desk is One minimized
    choose Three
    choose Two; picture 4-only-this-one
    desk is One minimized
}
echo "--- window manager"
cat "$T/windows.log"
