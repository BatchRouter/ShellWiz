# The taskbar on every edge in our own session: the window manager keeps the
# room free, changed while it runs. It fails with WRONG.
size
export XDG_CURRENT_DESKTOP=Wiz:GNOME
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
own() { echo "{\"appearance\": {\"animations\": false, $1}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; }
own '"show_pins": false'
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
foot() {
    inner env LD_LIBRARY_PATH="$libraries" "$LABWC_ROOT/usr/bin/foot" --title "$@" \
        sh -c "stty -echo; exec cat" >>"$T/foot.log" 2>&1 &
}
picture() { "$XT" still 3 shot "$T/$PAGE-$1.png"; }
free() {
    python3 -I -c 'import json,os,socket
link=socket.socket(socket.AF_UNIX); link.connect(os.environ["WIZ_WINDOWS"])
for line in link.makefile():
    news=json.loads(line)
    if news["is"]=="desk": print(*next(s for s in news["screens"] if s["primary"])["free"]); break'
}
sleep 4
W=${SIZE%x*} H=${SIZE#*x}
foot Notes; sleep 1.5
number=$(desk list | awk '$3 == "'"'"'Notes'"'"'" {print $1}')
desk ask "{\"do\":\"maximize\",\"id\":$number,\"on\":true}" >/dev/null
for shape in Full Floating; do
    for edge in Bottom Top Left Right; do
        name=${edge,,}-${shape,,}
        depth=48
        case $edge in Left | Right) depth=56 ;; esac
        [ $shape = Floating ] && depth=$((depth + 8))
        case $edge in
            Bottom) want="0 0 $W $((H - depth))" ;;
            Top) want="0 $depth $W $H" ;;
            Left) want="$depth 0 $W $H" ;;
            Right) want="0 0 $((W - depth)) $H" ;;
        esac
        own "\"show_pins\": false, \"bar_position\": \"$edge\", \"bar_shape\": \"$shape\""
        sleep 2.5
        if [ "$(free)" = "$want" ]; then echo "OK    $name kept room: $want"; else echo "WRONG $name kept room: $(free), not $want"; fi
        desk is Notes whole
        picture "$name-1-maximized"
        inner "$BIN" --toggle; sleep 1.2; picture "$name-2-start"; inner "$BIN" --toggle; sleep .5
    done
done
foot Whole --fullscreen; sleep 1.5; picture 9-fullscreen
grep -i panic "$T/windows.log"
