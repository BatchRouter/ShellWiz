# A screenshot of a whole page in our own session, of a Wayland and of an X11
# window. Every row of the page has to be there once.
size
export XDG_CURRENT_DESKTOP=Wiz:X-Cinnamon
mkdir -p "$XDG_CONFIG_HOME/autostart"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
LD_LIBRARY_PATH=$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu "$S/../../window-manager/target/debug/wiz-windows" \
    --window "$SIZE" -- env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "WIZ_WINDOWS=$(sed -n 's/^WIZ_WINDOWS=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
shots=$HOME/Pictures/Screenshots
sleep 5
"$XT" focus
for kind in wayland x11; do
    inner env GDK_BACKEND=$kind python3 -I "$S/pages/long_page.py" "$T" 3000 >>"$T/page.log" 2>&1 &
    sleep 3
    inner "$BIN" --do screenshot-page
    for _ in $(seq 80); do inner python3 -I "$S/desk.py" list 2>/dev/null | grep -q '"\?Screenshot' && break; sleep .25; done
    sleep 1.5; "$XT" still 3 shot "$T/own-$kind.png"
    "$XT" key Control_L+s sleep 2 key Escape sleep 1
    mv "$shots"/*.png "$T/taken-$kind.png" && python3 -I "$S/pages/whole_page.py" "$T/taken-$kind.png" "$T/page.png"
    kill $!; sleep 1
done
grep -i panic "$T"/*.log
