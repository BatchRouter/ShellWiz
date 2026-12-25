# The choices that the system keeps and that have a picture.
window_manager
gsettings set org.cinnamon.desktop.interface enable-animations false
wheel() { "$XT" move 820 450 wheel "$1" sleep .4 still; }
desktop
"$BIN" --settings desktop; "$XT" sleep 4 still 8
wheel 6; "$XT" shot "$T/scenes-1-background.png" key Alt_L+F4 sleep .5
"$BIN" --settings multitasking; "$XT" sleep 2 still shot "$T/scenes-2-windows.png"
wheel 3; "$XT" shot "$T/scenes-3-windows.png"
wheel 4; "$XT" shot "$T/scenes-4-windows.png"
grep -i panic "$T/shell.log"
