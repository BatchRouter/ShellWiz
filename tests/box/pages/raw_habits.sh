# What Settings says about windows, in our own session: clicks on a header,
# dragging from anywhere, the window under the pointer, snapping, and where a
# new window opens.
size
export XDG_CURRENT_DESKTOP=Wiz:GNOME
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
own() { echo "{\"appearance\": {$1}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; }
own '"animations": false'
chosen() { gsettings set org.gnome.desktop.wm.preferences "$1" "$2"; }
chosen focus-mode click
chosen auto-raise false
chosen action-double-click-titlebar toggle-maximize
chosen action-middle-click-titlebar lower
chosen action-right-click-titlebar menu
chosen mouse-button-modifier "<Super>"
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
desk() { python3 -I "$S/desk.py" "$@"; }
at() { desk at "$@"; }
foot() {
    inner env LD_LIBRARY_PATH="$libraries" "$LABWC_ROOT/usr/bin/foot" --title "$1" \
        --window-size-pixels "${2:-500x300}" sh -c "stty -echo; exec cat" >>"$T/foot.log" 2>&1 &
}
picture() { "$XT" still 3 shot "$T/habits-$1.png"; }
# Windows are moved by asking, so that each step begins at the same place.
place() {
    local number; number=$(desk list | awk -v name="'$1'" '$3 == name {print $1}')
    desk ask "{\"do\":\"place\",\"id\":$number,\"area\":[$2]}" >/dev/null
}
# shellcheck disable=SC2046
steps() {
    # They cover a corner of each other, and both headers are free.
    place Notes 100,120,600,420; place Paper 500,300,1000,600; sleep .5
    "$XT" focus dclick $(at Notes header); desk is Notes maximized
    "$XT" sleep .5 dclick $(at Notes header); desk is Notes free
    chosen action-double-click-titlebar toggle-maximize-vertically; sleep .5
    "$XT" dclick $(at Notes header); desk is Notes tall
    "$XT" sleep .5 dclick $(at Notes header); desk is Notes free
    "$XT" click $(at Paper header) sleep .5; desk is Paper front
    "$XT" mclick $(at Paper header); desk is Paper back; desk is Notes active
    "$XT" rclick $(at Notes header) sleep .5; picture 1-menu; "$XT" key Escape

    place Notes 100,120,600,420; sleep .5
    from=$(at Notes middle); before=$(desk list | grep Notes)
    "$XT" down Super_L drag $from $((${from% *} + 120)) $((${from#* } + 60)) up Super_L
    echo "moved: $before -> $(desk list | grep Notes)"
    from=$(at Notes corner); before=$(desk list | grep Notes)
    "$XT" down Super_L rdrag $((${from% *} - 40)) $((${from#* } - 40)) $((${from% *} + 60)) $((${from#* } + 10)) up Super_L
    echo "resized: $before -> $(desk list | grep Notes)"
    picture 2-no-start
    place Notes 100,120,600,420; sleep .5

    chosen focus-mode sloppy; sleep .5
    "$XT" move $(at Paper header) sleep .3; desk is Paper active; desk is Paper back
    chosen auto-raise true; sleep .5
    "$XT" move $(at Notes header) sleep .3 move $(at Paper header) sleep .7; desk is Paper front
    "$XT" move 720 860 sleep .3; desk is Paper active
    chosen focus-mode click; chosen auto-raise false

    "$XT" drag $(at Paper header) 0 400; desk is Paper left
    "$XT" drag $(at Paper header) 700 300; desk is Paper free
    own '"animations": false, "snap_edges": false, "new_windows": "Pointer"'; sleep 2
    "$XT" drag $(at Paper header) 0 400; desk is Paper free
    "$XT" move 1100 250; foot Third 300x200; sleep 1.5; desk is Third over 1100,250
    own '"animations": false, "new_windows": "Room"'; sleep 2
    foot Fourth 300x200; sleep 1.5; desk list; picture 3-room
    inner "$BIN" --settings multitasking & sleep 2.5; picture 4-settings
}
sleep 4
foot Notes; sleep 1; foot Paper; sleep 1.5
steps
grep -i panic "$T/windows.log"
echo "--- window manager"; cat "$T/windows.log"
