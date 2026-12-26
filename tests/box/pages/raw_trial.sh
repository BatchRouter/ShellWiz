# Tries the desktop out for a short time and looks at what is left afterwards.
# Uses a development build, which can make a trial shorter than 15 minutes.
window_manager
source "$T/keeper.sh"
export SHELLWIZ_TRY_SECONDS=${TRY:-60}
colors=$XDG_CONFIG_HOME/shellwiz
mkdir -p "$colors"
echo shellwiz >"$colors/theme.txt"
gsettings set org.cinnamon.desktop.interface gtk-theme Mint-Y
picture() { "$XT" move 500 300 still shot "$T/trial-$1.png"; }
# Everything a trial could leave behind, with what is in it.
left() {
    find "$HOME" "$XDG_RUNTIME_DIR/shellwiz" -type f ! -path '*/dconf/*' ! -name '*.lock' \
        ! -path '*/mesa_shader_cache*' ! -path '*/fontconfig/*' 2>/dev/null |
        sort | xargs -r -d '\n' md5sum
    gsettings get org.cinnamon.desktop.interface gtk-theme
}
running() { pgrep -fxc "$BIN( .*)?"; }
wait_for() { for _ in $(seq "$1"); do "${@:2}" && return; sleep .2; done; echo "NOT OK waited for ${*:2}"; }
over() { xwininfo -name "Trying it out" 2>/dev/null | grep -q IsViewable; }
bar() { xwininfo -name "ShellWiz Taskbar" 2>/dev/null | grep -q IsViewable; }
# button X Y: clicks inside the window of the trial.
button() {
    local place
    place=$(xwininfo -name "Trying it out" | awk '/Absolute/ {print $NF}')
    "$XT" click $(($1 + ${place%%$'\n'*})) $(($2 + ${place##*$'\n'}))
}
drawn() { xprop -name "ShellWiz Desktop" _NET_WM_OPAQUE_REGION 2>/dev/null | grep -q =; }
no_bar() { ! bar; }

left >"$T/before.txt"
"$BIN" --try >"$T/shell.log" 2>&1 &
trial=$!
wait_for 100 bar
wait_for 100 drawn
"$XT" sleep 2
picture 1-running
panel
"$BIN" --try; echo "a second one ended with $?"
# A setting, and the theme of other apps.
"$BIN" --settings themes
sleep 1.5
picture 2-settings
echo "kept in the trial: $(ls "$XDG_RUNTIME_DIR"/shellwiz/*.trial | tr '\n' ' ')"
cp "$XDG_RUNTIME_DIR"/shellwiz/*.trial/log/ShellWiz.log "$T/trial.log"
xwininfo -name "ShellWiz Desktop" | grep -E "Map State|error"
echo "in the own folder: $(ls "$XDG_CONFIG_HOME/ShellWiz" 2>/dev/null | tr '\n' ' ')"
echo wiz-files >"$colors/theme.txt"
"$BIN" --exit 2>/dev/null
wait_for 50 no_bar
cp "$XDG_RUNTIME_DIR"/shellwiz/*.trial/log/ShellWiz.log "$T/trial.log" 2>/dev/null
wait_for 50 over
picture 3-closed-by-hand
left >"$T/after.txt"
cmp -s "$T/before.txt" "$T/after.txt" && echo "OK nothing is left" ||
    { echo "NOT OK something is left"; diff "$T/before.txt" "$T/after.txt"; }
panel
# Once more, and this time until the time is up.
button 169 168
wait_for 100 bar
"$XT" sleep 4
"$XT" click 1141 876
wait_for 50 over
"$XT" sleep 1
picture 4-asked
"$XT" key Escape
start=$SECONDS
wait_for 500 no_bar
echo "ended by itself after $((SECONDS - start)) more seconds"
wait_for 50 over
picture 5-over
left >"$T/after.txt"
cmp -s "$T/before.txt" "$T/after.txt" && echo "OK nothing is left" ||
    { echo "NOT OK something is left"; diff "$T/before.txt" "$T/after.txt"; }
"$XT" key Escape
wait "$trial"; echo "the trial ended with $?, still running: $(running)"
# A closed terminal ends it as well, and puts everything back.
"$BIN" --try >>"$T/shell.log" 2>&1 &
trial=$!
wait_for 100 bar
kill -TERM "$trial"
wait_for 100 no_bar
wait_for 50 over
left >"$T/after.txt"
cmp -s "$T/before.txt" "$T/after.txt" && echo "OK nothing is left" || echo "NOT OK something is left"
"$XT" key Escape
wait "$trial"; echo "ended with $?"
