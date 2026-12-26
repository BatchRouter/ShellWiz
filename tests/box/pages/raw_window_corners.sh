# The corners of windows and the line around them, in our own window manager:
# Settings, a terminal, an old X11 app and an app with a bar of its own. The
# choice changes while they are open. SIZE=1920x1440 is a sharp
# screen at 150 %.
size
scale=1
[ "$SIZE" = 1920x1440 ] && scale=1.5
export XDG_CURRENT_DESKTOP=Wiz:GNOME
mkdir -p "$XDG_CONFIG_HOME/shellwiz" "$XDG_CONFIG_HOME/autostart"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
libraries=${LABWC_ROOT:+$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu}
env LD_LIBRARY_PATH="$libraries" "$S/../../window-manager/target/debug/wiz-windows" --window "$SIZE" \
    --scale "$scale" -- env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
# What all Wiz apps read. It is replaced at once, like the apps do it.
choose() {
    printf '%s\n' "$@" >"$XDG_CONFIG_HOME/shellwiz/look.new"
    mv "$XDG_CONFIG_HOME/shellwiz/look.new" "$XDG_CONFIG_HOME/shellwiz/look.txt"
    sleep 1.5
}
picture() { "$XT" still 3 shot "$T/corners-$scale-$1.png"; }
sleep 4
inner env LD_LIBRARY_PATH="$libraries" "${LABWC_ROOT:+$LABWC_ROOT/usr/bin/}foot" --title Terminal \
    --override colors.background=ffffff sh -c 'stty -echo; exec cat' >"$T/foot.log" 2>&1 &
sleep 1
inner env -u WAYLAND_DISPLAY python3 "$S/pages/entry_app.py" "$T/entry.txt" >"$T/entry.log" 2>&1 &
sleep 1
all() {
    choose; picture "$1-1-round"
    choose "corners small" "line thick"; picture "$1-2-small-thick"
    choose "corners square"; picture "$1-3-square"
    choose light "line thick"; picture "$1-4-light-thick"
}
all apps
inner "$BIN" --settings themes &
sleep 3
all settings
grep -i "panic\|corners" "$T/windows.log"
echo DONE
