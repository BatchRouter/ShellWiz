# Super+Shift+B in our own session: the window goes away, an icon gets the
# keyboard, the menu key opens its menu, and Escape brings the window back.
size
export XDG_CURRENT_DESKTOP=Wiz:GNOME
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
source "$T/a11y.sh"
libraries=${LABWC_ROOT:-}/usr/lib/$(uname -m)-linux-gnu
env LD_LIBRARY_PATH="$libraries" "$S/../../window-manager/target/debug/wiz-windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
check() { case $2 in *"$1"*) echo "OK: $3" ;; *) echo "NOT OK: $3: got '$2'" ;; esac >>"$T/keys.txt"; }
focus() { "$XT" still 3; "$S/access.py" focus 2>>"$T/access.err"; }
tree() { "$XT" still 3; "$S/access.py" tree 2>>"$T/access.err"; }
picture() { "$XT" still 3 shot "$T/desktop-keys-$1.png"; }
sleep 5
inner env LD_LIBRARY_PATH="$libraries" "${LABWC_ROOT:-}/usr/bin/foot" --title One sh -c "stty -echo; cat >$T/typed" >"$T/foot.log" 2>&1 &
sleep 3; "$XT" focus; picture 1-before
"$XT" key Super_L+Shift_L+b sleep 2; picture 2-icon
check "toggle button	Home" "$(focus)" "the keyboard comes to the first icon"
"$XT" key Menu sleep 1.2; picture 3-menu
check "push button	Open" "$(tree)" "the menu key opens the menu of an icon"
"$XT" key Escape sleep .8 key Escape sleep 2; picture 4-back
"$XT" type "back" key Return sleep .5
check "back" "$(cat "$T/typed")" "Escape brings the window and the keyboard back"
cat "$T/keys.txt"
grep -i panic "$T/windows.log"
