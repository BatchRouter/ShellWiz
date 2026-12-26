# The corners of the screen in our own session, where the window manager
# watches the pointer. It fails with WRONG. LIMIT=120
size
export XDG_CURRENT_DESKTOP=Wiz:GNOME
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
# Without what changes by itself, so that pictures can be compared.
calm='"animations": false, "desktop_clock": false, "desktop_system": false, "storage": false'
own() { echo "{\"appearance\": {$calm$1}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; }
echo "* $((${SIZE%x*} - 200)) $((${SIZE#*x} - 48)) 200 48" >"$T/clock.txt"
corners=', "corner_top_left": "overview", "corner_top_right": "settings"'
own "$corners"
libraries=$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu
env LD_LIBRARY_PATH="$libraries" "$S/../../window-manager/target/debug/wiz-windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
WIZ_WINDOWS=$(sed -n "s/^WIZ_WINDOWS=//p" "$T/windows.log")
export WIZ_WINDOWS
foot() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" LD_LIBRARY_PATH="$libraries" \
        "$LABWC_ROOT/usr/bin/foot" --title "$@" sh -c "stty -echo; exec cat" >>"$T/foot.log" 2>&1 &
}
# Whether a panel or a window with this title is on the screen.
seen() { python3 -I "$S/desk.py" list | grep -q "'$1'"; }
picture() { "$XT" still 3 shot "$T/$PAGE-$1.png"; }
# Our panels are not in the list of windows, so the overview is seen by its picture.
same() { python3 -I "$S/compare.py" "$T/$PAGE-$1.png" "$T/$PAGE-$2.png" --ignore "$T/clock.txt" >/dev/null 2>&1; }
is() { if "${@:2}"; then echo "OK    $1"; else echo "WRONG $1"; fi; }
not() { if "${@:2}"; then echo "WRONG $1"; else echo "OK    $1"; fi; }
right=$((${SIZE%x*} - 1))
sleep 4
foot Notes; foot Letters; sleep 2
"$XT" focus move 500 60 sleep .3; picture 1-before
"$XT" move 0 0 sleep 1; picture 2-overview
not "a rest at the top left shows all windows" same 1-before 2-overview
"$XT" key Escape sleep .5 move 500 60 sleep .5; picture 3-closed
is "Escape closes them" same 1-before 3-closed
"$XT" move 0 0 move 500 60 sleep .8; picture 4-quick
is "a quick visit does nothing" same 1-before 4-quick
"$XT" move $right 0 sleep 1.5
is "a rest at the top right opens the settings" seen Settings
"$XT" move 500 60 sleep .3 key Alt_L+F4 sleep .8
foot Film --fullscreen; sleep 1.5
"$XT" move 500 60 sleep .3 move 0 0 sleep 1; picture 5-film
own "$corners, \"corners_full_screen\": true"
"$XT" move 500 60 sleep 2 move 0 0 sleep 1; picture 6-over-film
not "a full-screen app is left alone until that is chosen" same 5-film 6-over-film
"$XT" key Escape sleep .5
pkill -f "title Film"; sleep .5
env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
    "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$BIN" --settings gestures &
sleep 2.5; picture 7-swipes
grep -i panic "$T/windows.log"
echo DONE
