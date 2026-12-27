# Night light in our own session: the page Display and the tile, on and off.
# The window manager runs in a window here, which has no gamma table.
size
export XDG_CURRENT_DESKTOP=Wiz:GNOME
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
echo '{"on":true,"sunset":false,"from":0,"until":1439,"warmth":3400}' >"$XDG_CONFIG_HOME/ShellWiz/night.json"
libraries=$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu
env LD_LIBRARY_PATH="$libraries" "$S/../../window-manager/target/debug/wiz-windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
WIZ_WINDOWS=$(sed -n "s/^WIZ_WINDOWS=//p" "$T/windows.log")
export WIZ_WINDOWS
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
sleep 4
"$XT" focus
inner "$BIN" --settings display
sleep 2
"$XT" move 700 450 wheel 30 still 2 shot "$T/night-1-page.png"
"$XT" click 658 677 sleep 1.5 still 2 shot "$T/night-2-skipped.png"
cat "$XDG_CONFIG_HOME/ShellWiz/night.json"
echo
"$XT" click 1192 115 sleep 1 click 1260 876 sleep 1.5 click 1100 815 sleep 1.5 move 700 200 still 2 shot "$T/night-3-tile.png"
cat "$XDG_CONFIG_HOME/ShellWiz/night.json"
echo
grep -i panic "$T/windows.log"
