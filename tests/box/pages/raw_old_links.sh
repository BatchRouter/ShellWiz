# Links to the settings of other desktops open our pages, and the old windows
# are gone from search.
mkdir -p "$T/both" "$HOME/Desktop" "$XDG_CONFIG_HOME"
cp "$BIN" "$T/both/shellwiz"
printf '#!/bin/sh\necho "first in PATH: ${PATH%%%%:*}"\nls -l "${PATH%%%%:*}" | cut -d" " -f9-\n' >"$T/both/wiz-windows"
chmod +x "$T/both/wiz-windows"
"$T/both/shellwiz" --sign-in --wayland
links=$XDG_RUNTIME_DIR/shellwiz/links
echo "without a taskbar:"; "$links/gnome-control-center" wifi 2>&1 | head -2
window_manager; desktop
app=$!
open() { "$links/$@"; echo "$* ended with $?"; "$XT" sleep 1.5 still shot "$T/links-$n.png"; n=$((n + 1)); }
n=1
open gnome-control-center wifi
open cinnamon-settings display
open systemsettings kcm_unknown
"$XT" key Escape sleep .5
for word in firewall "update man" "login win" "disk us" "driver man"; do
    "$XT" key Super_L sleep 1 type "$word" sleep 1.5 still shot "$T/links-search-${word// /-}.png" key Escape sleep .5 key Escape sleep .8
done
kill $app; wait $app 2>/dev/null
rm -r "$T/both"
grep -i panic "$T/shell.log"
