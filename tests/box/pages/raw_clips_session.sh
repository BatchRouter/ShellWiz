# The clipboard in our own window manager, where the taskbar is a Wayland app:
# copies from Wayland and X11 apps, passwords, pasting a chosen one into both,
# the Super+V shortcut, and what other programs are not shown.
size
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
windows=$S/../../window-manager/target/debug/wiz-windows
libraries="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu"
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" "$XDG_CONFIG_HOME/autostart"
# A welcome window that opens late would take the keys of the steps.
printf '[Desktop Entry]\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/mintwelcome.desktop"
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

# An app with a window, which presses a key to copy.
copies() {
    inner env GDK_BACKEND="$1" python3 -I "$S/pages/clip_app.py" copy "${@:2}" >>"$T/app.log" 2>&1 &
    app=$!; sleep 2; "$XT" focus key c sleep 1.5
}
copies wayland UTF8_STRING="a password from wayland" x-kde-passwordManagerHint=secret
check "$(pasted)" "a password from wayland" "the password was copied"
kill $app; sleep .5
copies x11 UTF8_STRING="a second X11 copy"
kill $app; sleep .5

inner python3 -I "$S/pages/copy.py" UTF8_STRING="an X11 password" x-kde-passwordManagerHint=secret &
sleep 1.5
inner python3 -I "$S/pages/copy.py" UTF8_STRING="from an X11 program" &
sleep 1.5
check "$(pasted)" "from an X11 program" "a Wayland app pastes what an X11 program copied"

"$XT" key Super_L+v sleep 1.5; picture 1-super-v
"$XT" key Down key Down key Return sleep 1
check "$(pasted)" "from a wayland app" "a Wayland app pastes the chosen entry"
open_panel; picture 2-after-choosing
"$XT" key Down key Return sleep 1
rm -f "$T/pasted-x11"
inner env GDK_BACKEND=x11 python3 -I "$S/pages/clip_app.py" paste /tmp/box/pasted-x11 >>"$T/app.log" 2>&1 &
sleep 2; "$XT" focus key p sleep 1.5
check "$(cat "$T/pasted-x11")" "a second X11 copy" "an X11 app pastes the chosen entry"

# A picture that is too large for one piece, from X11 and back to it.
python3 -c 'import os; from PIL import Image
Image.frombytes("RGB", (400, 300), os.urandom(360000)).save("/tmp/box/noise.png")'
inner python3 -I "$S/pages/copy.py" image/png=@"$T/noise.png" &
sleep 2
open_panel; picture 3-picture
"$XT" key Return sleep 1
rm -f "$T/pasted-x11"
inner env GDK_BACKEND=x11 python3 -I "$S/pages/clip_app.py" paste /tmp/box/pasted-x11 >>"$T/app.log" 2>&1 &
sleep 2; "$XT" focus key p sleep 2
check "$(cat "$T/pasted-x11")" "a picture of 400x300" "a large picture is kept and pasted"

# A program that is not ours is not shown the way to watch the clipboard.
shown=$(inner python3 -I "$S/pages/globals.py")
check "$(grep -c '^wl_compositor$' <<<"$shown")" 1 "the list of globals was read"
check "$(grep -c data_control <<<"$shown")" 0 "another program is not shown the clipboard watcher"
grep -i -E "panic|clipboard" "$T/windows.log" | head
tail -n 5 "$T/app.log"
