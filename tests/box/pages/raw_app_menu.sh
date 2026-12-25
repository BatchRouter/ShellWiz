# The menu of a pinned app: its recent files and tasks, and without recent files
# when they are turned off.
window_manager
apps=$XDG_DATA_HOME/applications
mkdir -p "$apps" "$XDG_CONFIG_HOME/ShellWiz" "$T/home/Documents"
printf '#!/bin/sh\nfor a in "$@"; do printf "opened [%%s]\\n" "$a"; done >>"%s"\n' "$T/opened" >"$T/opener"
chmod +x "$T/opener"
cat >"$apps/reader.desktop" <<END
[Desktop Entry]
Type=Application
Name=Reader
Exec=$T/opener %F
Icon=accessories-text-editor
Actions=new;private;

[Desktop Action new]
Name=New document
Exec=$T/opener --new

[Desktop Action private]
Name=New private window
Exec=$T/opener --private
END
echo "{\"taskbar_pins\": [{\"label\": \"Reader\", \"path\": \"$apps/reader.desktop\", \"kind\": \"App\"}]}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
{
    echo '<?xml version="1.0" encoding="UTF-8"?><xbel version="1.0">'
    for n in 1 2 3 4 5 6 7 8; do
        echo text >"$T/home/Documents/Report $n.txt"
        cat <<END
<bookmark href="file:///tmp/box/home/Documents/Report%20$n.txt"><info><metadata owner="http://freedesktop.org"><bookmark:applications><bookmark:application name="Reader" exec="&apos;opener %u&apos;" modified="2026-12-0${n}T10:00:00Z" count="1"/></bookmark:applications></metadata></info></bookmark>
END
    done
    echo '</xbel>'
} >"$XDG_DATA_HOME/recently-used.xbel"
desktop
menu() { "$XT" rclick 819 875 sleep 1.5 still shot "$T/app_menu-$1.png"; }
"$XT" move 700 300 sleep 3 still
menu 1
# The newest file, then the first task.
"$XT" click 760 520 sleep 1.5
"$XT" rclick 819 875 sleep 1.5 click 760 719 sleep 1.5
gsettings set org.cinnamon.desktop.privacy remember-recent-files false
menu 2-off
echo "opened:"
cat "$T/opened"
grep -i panic "$T/shell.log"
