# Tray icons on a column: in the panel, dragged onto the bar, in front of each
# other, and the pointer on one. The taskbar is on the right.
window_manager
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
echo '{"appearance": {"bar_position": "Right"}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
picture() { "$XT" still shot "$T/$PAGE-$1.png"; }
tray() { python3 -I "$T/app_made_up.py" "$1" 0 tray="$2" >>"$T/tray.log" 2>&1 & "$XT" sleep .8; }
desktop
tray amber f2a33c
tray berry e0527a
tray cedar 4cbf7a
"$XT" sleep 3 click 1413 692 sleep 1.2 still; picture 1-panel
drag() {
    "$XT" move "$1" "$2" sleep .3 press sleep .2 move $(($1 - 12)) "$2" sleep .1
    "$XT" move $((($1 + $3) / 2)) $((($2 + $4) / 2)) sleep .3 move "$3" "$4" sleep .5 release sleep 1
}
read -r x y <<<"${FIRST:-1010 488}"
drag $x $y 1413 662; picture 2-first
drag $x $y 1413 620; picture 3-second
"$XT" key Escape sleep .5 move 1413 ${HOVER:-650} sleep 1; picture 4-name
grep -i panic "$T/shell.log"
