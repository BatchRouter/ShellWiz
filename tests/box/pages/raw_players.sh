# The buttons of a music player under the preview of its one window.
window_manager
mkdir -p "$XDG_DATA_HOME/applications"
printf '[Desktop Entry]\nType=Application\nName=Tune\nExec=true\nStartupWMClass=Tune\nIcon=multimedia-player\n' \
    >"$XDG_DATA_HOME/applications/tune.desktop"
desktop
python3 -I "$T/app_made_up.py" tune 1 player >"$T/tune.log" &
"$XT" sleep 2.5 still
# The player is the last app on the bar.
x=${APP:-945}
"$XT" move $x 875 sleep 2 still shot "$T/players-1-preview.png"
# Next, then the same again after the player says it is at its last song.
"$XT" move $((x + 40)) ${ROW:-826} sleep .5 click $((x + 40)) ${ROW:-826} sleep 1 still shot "$T/players-2-next.png"
"$XT" click $x ${ROW:-826} sleep 1.5 still shot "$T/players-3-paused.png"
echo last >"$T/tune.player"
"$XT" sleep 2.5 still shot "$T/players-4-last.png"
cat "$T/tune.log"
grep -i panic "$T/shell.log"
