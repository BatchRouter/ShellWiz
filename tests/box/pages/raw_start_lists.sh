# Recent apps and files in Start: shown, one removed, without the system's own
# list, and switched off.
window_manager
source "$T/raw_start_common.sh"
picture() { "$XT" move 1430 300 still 1.5 shot "$T/lists-$1.png"; }
echo trip >"$HOME/Documents/Trips/plan.txt"
echo sum >"$HOME/Documents/budget.ods"
used() {
    printf '<bookmark href="file://%s" added="%s" modified="%s" visited="%s"></bookmark>\n' \
        "$1" "$2" "$2" "$2"
}
{
    echo '<?xml version="1.0" encoding="UTF-8"?><xbel version="1.0">'
    used "$HOME/Documents/Trips/plan.txt" 2026-03-02T10:00:00Z
    used "$HOME/Documents/budget.ods" 2026-03-01T10:00:00Z
    used "$HOME/Documents/gone.txt" 2026-03-03T10:00:00Z
    echo '</xbel>'
} >"$XDG_DATA_HOME/recently-used.xbel"
desktop
app=$!
open; picture 1-recent
# Down past the five pins to the first new app, then its menu.
"$XT" key Down key Down key Down key Down key Down key Down sleep .3; picture 2-marked
"$XT" key Down key Down key Down key Down sleep .3 key Shift_L+F10 sleep .8; picture 3-menu-of-a-file
"$XT" key Down key Down key Return sleep 1.2; picture 4-removed
close
open; picture 5-still-removed
close
gsettings set org.cinnamon.desktop.privacy remember-recent-files false
open; picture 6-system-keeps-no-files
close
gsettings set org.cinnamon.desktop.privacy remember-recent-files true
echo "removed: $(cat "$XDG_CONFIG_HOME/ShellWiz/recent-hidden.json")"
kill $app; wait $app 2>/dev/null
sed -i 's/^{/{"appearance":{"show_recent":false},/' "$saved"
desktop
app=$!
open; picture 7-switched-off
echo "file after switching off: $(ls "$XDG_CONFIG_HOME/ShellWiz/recent-hidden.json" 2>/dev/null || echo gone)"
close
"$BIN" --settings taskbar; "$XT" sleep 2 still; picture 8-settings
kill $app 2>/dev/null
grep -i panic "$T/shell.log"
