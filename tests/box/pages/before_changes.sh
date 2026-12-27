mkdir -p "$XDG_CONFIG_HOME/ShellWiz" $T/bin-changes
echo '{"appearance":{"left":true,"clock_seconds":true}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
gsettings set org.cinnamon.settings-daemon.plugins.color night-light-enabled true
gsettings set org.cinnamon.desktop.wm.preferences num-workspaces 7
gsettings set org.cinnamon.desktop.interface text-scaling-factor 1.25
# Answers every window for choosing a file with the same file.
printf '#!/bin/sh\necho "zenity $*" >>"$CALLS"\necho "%s/settings.json"\n' "$T" >$T/bin-changes/zenity
chmod +x $T/bin-changes/zenity
export PATH=$T/bin-changes:$PATH
