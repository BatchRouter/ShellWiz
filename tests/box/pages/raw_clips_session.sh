# The clipboard in our own window manager, where the taskbar is a Wayland app:
# copies from a Wayland app and from an X11 program, and pasting a chosen one.
size
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
windows=$S/../../window-manager/target/debug/wiz-windows
libraries="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu"
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
echo '{"appearance":{"clipboard_history":true}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
LD_LIBRARY_PATH=$libraries "$windows" --window "$SIZE" -- env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
terminal() { inner env LD_LIBRARY_PATH="$libraries" "$LABWC_ROOT/usr/bin/foot" sh -c "$1" >>"$T/foot.log" 2>&1 & sleep 1.5; "$XT" focus; }
picture() { "$XT" still 3 shot "$T/clips_session-$1.png"; }
open_panel() { inner "$BIN" --do clipboard; sleep 1.5; }
# What a Wayland app gets when it pastes.
pasted() {
    rm -f "$T/pasted"
    terminal 'cat >/tmp/box/pasted'
    "$XT" key Control_L+Shift_L+v sleep .8  key Return sleep .3 key Control_L+d sleep .8
    cat "$T/pasted"
}
sleep 4

# A terminal copies with a key press behind it, as Wayland asks for.
terminal 'read line; printf "\033]52;c;%s\a" "$(printf "from a wayland app" | base64)"; exec sleep 60'
"$XT" key Return sleep 1.5
check "$(pasted)" "from a wayland app" "the Wayland app did copy"
open_panel; picture 1-after-wayland-copy
"$XT" key Escape sleep .5

inner python3 -I "$S/pages/copy.py" UTF8_STRING="from an X11 program" &
sleep 1.5
check "$(pasted)" "from an X11 program" "a Wayland app pastes what an X11 program copied"
inner python3 -I "$S/pages/copy.py" UTF8_STRING="a second X11 copy" &
sleep 1.5
open_panel; picture 2-after-x11-copies
"$XT" key Down key Return sleep 1
check "$(pasted)" "from an X11 program" "a Wayland app pastes the chosen entry"
grep -i -E "panic|clipboard" "$T/windows.log" | head
