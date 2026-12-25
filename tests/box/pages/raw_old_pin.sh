# A pin of the desktop's own settings keeps its icon and opens ours.
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
cat >"$XDG_CONFIG_HOME/ShellWiz/desktop.json" <<'J'
{"pins": [{"label": "System Settings", "path": "/usr/share/applications/cinnamon-settings.desktop", "kind": "App"}]}
J
window_manager
desktop
"$XT" sleep .5 move 1100 300 still shot "$T/old_pin-1.png" click 820 875 sleep 1.2 shot "$T/old_pin-2.png"
grep -i panic "$T/shell.log"
