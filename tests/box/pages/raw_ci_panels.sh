# Start and the panels of the taskbar open and close again. Part of screens.sh.
window_manager
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" && touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
desktop
"$S/screens.py" panels
grep -i panic "$T/shell.log"
