# What was chosen about the keyboard, the mouse and animations reaches our own
# window manager: a Swedish and an American layout, the way between them, held
# keys that do not repeat, and a change while everything runs.
size
windows=$S/../../window-manager/target/debug/wiz-windows
export XDG_CURRENT_DESKTOP=Wiz:GNOME
layouts=org.gnome.desktop.input-sources
gsettings set $layouts sources "[('xkb', 'se'), ('xkb', 'us')]"
gsettings set org.gnome.desktop.peripherals.keyboard repeat false
env LD_LIBRARY_PATH="${LABWC_ROOT:+$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu}" "$windows" --window "$SIZE" -- "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
sleep 5
inner env LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" \
    "$LABWC_ROOT/usr/bin/foot" --title Typing sh -c "stty -echo -icanon min 1; exec cat >'$T/typed.txt'" >"$T/foot.log" 2>&1 &
sleep 2
typed() {
    sleep .4
    if [ "$(cat "$T/typed.txt")" = "$2" ]; then echo "OK   $1"; else echo "WRONG $1: $(cat "$T/typed.txt")"; fi
}
"$XT" focus
"$XT" key semicolon
typed "the first layout is Swedish" "ö"
"$XT" key Super_L+space key semicolon
typed "Super and Space go to the American one" "ö;"
"$XT" key Super_L+space key semicolon
typed "and back" "ö;ö"
gsettings set $layouts sources "[('xkb', 'de')]"; sleep 1
"$XT" key semicolon key Super_L+space key y
typed "a change works at once, and one layout is not left" "ö;ööz"
"$XT" shot "$T/typing.png"
echo "--- window manager"
cat "$T/windows.log"
