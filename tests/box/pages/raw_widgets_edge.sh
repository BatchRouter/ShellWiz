# Widgets against a taskbar on the right edge: a saved place at that edge stays
# beside the bar.
window_manager
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME/ShellWiz"
config=$XDG_CONFIG_HOME/ShellWiz
echo '{"appearance": {"bar_position": "Right"}}' >"$config/desktop.json"
echo '{"displays":{"XWAYLAND0":[{"kind":"clock","on":false,"switch":true},{"kind":"storage","on":false,"switch":true},{"kind":"load","on":false,"switch":true},
{"kind":"tasks","on":true,"place":{"right":true,"bottom":false,"x":0,"y":0}},
{"kind":"player","on":true,"place":{"right":true,"bottom":true,"x":0,"y":0}}]}}' >"$config/widgets.json"
desktop
"$XT" move 600 500 sleep 2 still shot "$T/widgets_edge-1-right.png"
grep -i panic "$T/shell.log"
