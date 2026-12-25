# A new file from a template, then the choices on the Desktop page and its
# button for the edit mode.
window_manager
mkdir -p "$HOME/Desktop" "$HOME/Templates" "$XDG_CONFIG_HOME"
printf 'Dear ' > "$HOME/Templates/Letter.txt"
printf 'a,b\n' > "$HOME/Templates/Table.csv"
picture() { "$XT" still shot "$T/templates-$1.png"; }
desktop
"$XT" rclick 500 200 sleep .6 move 570 477 sleep 1; picture 1-menu
"$XT" move 650 477 sleep .3 click 760 477 sleep 2.5; picture 2-made
ls "$HOME/Desktop"
# The same one again gets another name.
"$XT" click 900 300 sleep .5 rclick 500 200 sleep .6 move 570 477 sleep 1 move 650 477 sleep .3 click 760 477 sleep 2.5
ls "$HOME/Desktop"
cat "$HOME/Templates/Letter.txt"; echo
"$XT" click 900 300 sleep .5
"$BIN" --settings desktop; "$XT" sleep 3 still; picture 3-settings

"$XT" click 637 210 sleep 3; picture 4-color
"$XT" click 770 210 sleep 2; picture 5-folder
"$XT" click 930 210 sleep 2; picture 6-displays
"$XT" move 700 500 wheel 30 sleep 1.5; picture 7-widgets

"$XT" click 540 664 sleep 1.5 click 1192 77 sleep 1.5; picture 8-edit-from-settings
grep -i panic "$T/shell.log"
