# Emoji in our own window manager: typed into a Wayland text field, and copied
# for an X11 app, which cannot be handed text.
size
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: got '$1'"; }
windows=$S/../../window-manager/target/debug/wiz-windows
libraries="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu"
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" "$XDG_CONFIG_HOME/autostart"
# A welcome window that opens late would take the keys of the steps.
printf '[Desktop Entry]\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/mintwelcome.desktop"
LD_LIBRARY_PATH=$libraries "$windows" --window "$SIZE" -- env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
picture() { "$XT" still 3 shot "$T/emoji_session-$1.png"; }
open_panel() { inner "$BIN" --do emoji; sleep 2; }
choose() { "$XT" type "$1" sleep .8 key Return sleep 2; }
sleep 4
inner env GDK_BACKEND=wayland WAYLAND_DEBUG=client python3 -I "$S/pages/entry_app.py" "$T/typed" >>"$T/app.log" 2>&1 & app=$!
sleep 2.5; "$XT" focus
open_panel; choose "grinning face"
open_panel; choose "family man woman girl"
open_panel; choose "euro"
check "$(cat "$T/typed")" "😀👨‍👩‍👧€" "typed into a Wayland field"
"$XT" key Super_L+period sleep 1.5; picture 1-super-period
"$XT" key Escape sleep .8
kill $app; sleep .8
inner env GDK_BACKEND=x11 python3 -I "$S/pages/entry_app.py" "$T/typed-x11" >>"$T/app.log" 2>&1 &
sleep 2.5; "$XT" focus
open_panel; "$XT" type "euro" sleep .8 key Return sleep .6; picture 2-copied
sleep 2; "$XT" key Control_L+v sleep 1
check "$(cat "$T/typed-x11")" "€" "copied for an X11 app and pasted"
grep -i -E "panic|emoji|text" "$T/windows.log" | head
