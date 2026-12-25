# Screenshots in our own session: the Print keys, a chosen shortcut, saving,
# pasting into an app, a kept picture, and nothing while the screen is locked.
# Needs `wiz-lock` in target/loginwiz/target/debug.
size
export PATH=$T/bin:$S/../../target/loginwiz/target/debug:$PATH XDG_CURRENT_DESKTOP=Wiz:X-Cinnamon
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
echo '{"appearance": {"own_lock": true, "animations": false}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
gsettings set org.cinnamon.desktop.keybindings.media-keys area-screenshot "['<Super>F9']"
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
    inner env LD_LIBRARY_PATH="$libraries" "$LABWC_ROOT/usr/bin/foot" --title "$1" \
        --window-size-pixels 500x300 sh -c "$2" >>"$T/foot.log" 2>&1 &
}
picture() { "$XT" still 3 shot "$T/own-$1.png"; }
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
running() { pgrep -f -- "--shot $1" >/dev/null && echo yes || echo no; }
files() { find "$HOME/Pictures/Screenshots" -name '*.png' 2>/dev/null | wc -l; }
left() { find "$XDG_RUNTIME_DIR" -maxdepth 1 -name 'wiz-picture-*' -o -maxdepth 1 -name 'wiz-shot-*' | wc -l; }
sleep 5
foot Notes "echo Some notes; exec cat"
sleep 2
"$XT" focus
picture 0-before
"$XT" key Print sleep 3; picture 1-print
check "$(running pick)" yes "Print opens the picker"
"$XT" key Escape sleep 1
check "$(running pick)" no "Escape leaves it"
"$XT" key Print sleep 3 drag 300 200 800 560 sleep 3; picture 2-editor
"$XT" key Control_L+s sleep 1.5; check "$(files)" 1 "saved"
cp "$HOME"/Pictures/Screenshots/*.png "$T/"
"$XT" key Control_L+c sleep 2
inner python3 -I "$S/pages/clipboard.py" image/png "$T/clipboard.png"
check "$(head -c 4 "$T/clipboard.png" | tail -c 3)" PNG "a picture on the clipboard"
"$XT" key k sleep 3; picture 3-kept
desk list
check "$(desk list | grep -c 'wiz-kept-picture.*on_top')" 1 "the kept picture stays on top"
"$XT" key Print sleep 4; picture 4-picker-without-kept
"$XT" key Escape sleep 1; picture 5-kept-again
"$XT" key Shift_L+Print sleep 3; check "$(running area)" yes "Shift and Print choose an area"
"$XT" key Escape sleep 1
"$XT" key Super_L+F9 sleep 3; check "$(running area)" yes "the chosen shortcut is followed"
"$XT" key Escape sleep 1
"$XT" key Alt_L+Print sleep 4; picture 6-window
check "$(running edit)" yes "Alt and Print take the window in use"
"$XT" key Escape sleep 1
# The color goes into an app through the clipboard.
inner "$BIN" --do pick-color; sleep 3; "$XT" move 500 400 sleep 1; picture 7-magnifier
"$XT" click 500 400 sleep 2
foot Paste "exec cat >$T/pasted.txt"
sleep 2
"$XT" key Control_L+Shift_L+v sleep .5 key Return sleep 1
grep -q '^#[0-9a-f]\{6\}' "$T/pasted.txt" && echo "OK: pasted $(cat "$T/pasted.txt")" || echo "NOT OK: nothing pasted"
check "$(left)" 0 "no file is left behind"

# Asked directly, the window manager writes a file, but never of a locked screen.
ask='{"do":"capture","area":[0,0,100,100],"cursor":false}'
desk ask "$ask"; check "$(left)" 1 "a picture for whoever asks while open"
find "$XDG_RUNTIME_DIR" -maxdepth 1 -name 'wiz-picture-*' -delete
"$XT" key Super_L+l
desk locked true && echo "OK: locked" || echo "NOT OK: locked"
sleep 2
desk ask "$ask"; check "$(left)" 0 "no picture from the window manager while locked"
"$XT" key Print sleep 2; check "$(running pick)" no "Print does nothing while locked"
inner timeout 10 "$BIN" --shot screen 2>&1 | head -1
check "$(left)" 0 "no picture from the program while locked"
check "$(files)" 1 "nothing was saved meanwhile"
grep -i panic "$T/windows.log"
echo "--- window manager"; cat "$T/windows.log"
