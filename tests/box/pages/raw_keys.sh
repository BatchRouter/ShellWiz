# The special keys of a keyboard and the shortcuts from Settings in our own
# session: volume, brightness, microphone, Caps Lock, a layout, halves of the
# screen, workspaces, an own shortcut and the power button. Then the same with
# the screen locked, where only harmless ones work.
size
export SHELLWIZ_HW_ROOT=$T/hw PATH=$T/bin:$S/../../target/loginwiz/target/debug:$PATH XDG_CURRENT_DESKTOP=Wiz:GNOME
light=$T/hw/sys/class/backlight/made_up
mkdir -p "$light" "$T/hw/sys/class/leds/made_up::kbd_backlight" "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz"
echo raw >"$light/type"; echo 480 >"$light/brightness"; echo 960 >"$light/max_brightness"
echo 0 >"$T/hw/sys/class/leds/made_up::kbd_backlight/brightness"
echo 2 >"$T/hw/sys/class/leds/made_up::kbd_backlight/max_brightness"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
echo '{"appearance": {"own_lock": true}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
"$S/pages/login_made_up.py" "$T/login.log" &
for _ in $(seq 50); do grep -q ready "$T/login.log" 2>/dev/null && break; sleep .1; done
gsettings set org.gnome.desktop.input-sources sources "[('xkb', 'us'), ('xkb', 'se')]"
gsettings set org.gnome.desktop.wm.preferences num-workspaces 3
gsettings set org.gnome.desktop.wm.keybindings switch-to-workspace-right "['<Super>Page_Down']"
gsettings set org.gnome.settings-daemon.plugins.power power-button-action interactive
own=/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/
gsettings set org.gnome.settings-daemon.plugins.media-keys custom-keybindings "['$own']"
schema=org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:$own
gsettings set $schema name "Made up"
gsettings set $schema command "echo pressed >>$T/own.txt"
gsettings set $schema binding "<Super>F2"
windows=$S/../../window-manager/target/debug/wiz-windows
env LD_LIBRARY_PATH="${LABWC_ROOT:+$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu}" "$windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
WIZ_WINDOWS=$(sed -n "s/^WIZ_WINDOWS=//p" "$T/windows.log")
export WIZ_WINDOWS
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
is() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
last() { grep "$1" "$2" 2>/dev/null | tail -1; }
picture() { "$XT" shot "$T/keys-$1.png"; }
sleep 5
inner env LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" \
    "$LABWC_ROOT/usr/bin/foot" --title Notes sh -c "stty -echo; exec cat" >"$T/foot.log" 2>&1 &
sleep 2
"$XT" focus
"$XT" key XF86AudioRaiseVolume sleep .5; picture 1-volume; sleep .5
is "$(last set-sink-volume "$CALLS")" "pactl set-sink-volume speakers 49152 49152" "volume from 70 to 75"
"$XT" key Shift_L+XF86AudioLowerVolume sleep 1
is "$(last set-sink-volume "$CALLS")" "pactl set-sink-volume speakers 48497 48497" "one percent less with Shift"
"$XT" key XF86AudioMicMute sleep .4; picture 2-microphone; sleep .6
is "$(last set-source-mute "$CALLS")" "pactl set-source-mute @DEFAULT_SOURCE@ toggle" "microphone"
"$XT" key XF86MonBrightnessUp sleep .4; picture 3-light; sleep .6
is "$(last SetBrightness "$T/login.log")" "SetBrightness backlight made_up 528" "screen from 50 to 55"
"$XT" key Caps_Lock sleep .4; picture 4-caps; "$XT" key Caps_Lock sleep .4
"$XT" key Super_L+space sleep .4; picture 5-layout; "$XT" key Super_L+space
sleep 2; picture 6-gone
"$XT" key Super_L+Left sleep .5; python3 -I "$S/desk.py" is Notes left
"$XT" key Super_L+F2 sleep 1; is "$(cat "$T/own.txt" 2>/dev/null)" pressed "an own shortcut"
"$XT" key Super_L+Next
python3 -I "$S/desk.py" workspace 1 && echo "OK: the next workspace" || echo "NOT OK: the next workspace"
inner env LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" \
    "$LABWC_ROOT/usr/bin/foot" --fullscreen --title Whole sh -c "stty -echo; exec cat" >>"$T/foot.log" 2>&1 & whole=$!
sleep 1.5; "$XT" key XF86AudioMute sleep .5; picture 9-over-a-full-screen; kill $whole; sleep .5
"$XT" key XF86PowerOff sleep 1.5; picture 7-power; "$XT" key Escape key Escape
grep -q "Inhibit handle-power-key" "$T/login.log" && echo "OK: the power button is ours" || echo "NOT OK: the power button is ours"
"$XT" key Super_L+l
python3 -I "$S/desk.py" locked true && echo "OK: locked" || echo "NOT OK: locked"
sleep 1.5
"$XT" key XF86AudioRaiseVolume sleep .5; picture 8-locked; sleep .5
is "$(last set-sink-volume "$CALLS")" "pactl set-sink-volume speakers 51773 51773" "volume while locked"
"$XT" key Super_L+F2 sleep 1; is "$(cat "$T/own.txt")" pressed "no own shortcut while locked"
grep -i panic "$T/windows.log"
echo "--- login"; cat "$T/login.log"
echo "--- window manager"; cat "$T/windows.log"
