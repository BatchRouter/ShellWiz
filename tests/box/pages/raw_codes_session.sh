# Short codes in our own window manager: a Wayland window with a text field, a
# password field and a field of several lines, and a terminal. Run with
# LIMIT=150.
size
source "$T/codes_made_up.sh"
windows=$S/../../window-manager/target/debug/wiz-windows
libraries="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu"
mkdir -p "$XDG_CONFIG_HOME/autostart"
# A welcome window that opens late would take the keys of the steps.
printf '[Desktop Entry]\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/mintwelcome.desktop"
LD_LIBRARY_PATH=$libraries "$windows" --window "$SIZE" -- env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
read_of() { cat "$T/$1" 2>/dev/null; }
typed() { "$XT" type "$1" sleep 1.5; }
sleep 4
inner env GDK_BACKEND=wayland python3 -I "$T/codes_app.py" "$T" >"$T/app.log" 2>&1 & app=$!
sleep 2.5; "$XT" focus

typed "to ;mail"
check "$(read_of plain)" "to someone@example.org" "a code becomes its text"
"$XT" key Control_L+a key BackSpace sleep .4; typed ";hi"; typed "you"
"$XT" still 3 shot "$T/codes_session-1.png"
# GTK keeps the line break there and shows a sign for it.
check "$(read_of plain)" $'Hello you,\nBest regards' "the cursor, in a field of one line"
"$XT" key Tab sleep .4; typed ";mail"
check "$(read_of secret)" ";mail" "not in a password field"
"$XT" key Tab sleep .4; typed ";hi"; typed "you"
check "$(read_of lines)" $'Hello you,\nBest regards' "two lines and the cursor"
"$XT" still 3 shot "$T/codes_session-2.png"
kill "$app"; sleep .8

# A terminal is on the list from the start.
inner env LD_LIBRARY_PATH="$libraries" "$LABWC_ROOT/usr/bin/foot" sh -c 'read -r line; printf %s "$line" >/tmp/box/term; sleep 20' >"$T/foot.log" 2>&1 &
sleep 2; "$XT" focus type ";mail" sleep 1.5 key Return sleep 1
check "$(read_of term)" ";mail" "not in a terminal"
grep -i -E "panic|code|text" "$T/windows.log" | head
