# The photo widget: no folder, an empty one, one that is gone, pictures, the
# fade to another picture and the same without animations.
window_manager
mkdir -p "$HOME/Desktop" "$HOME/pictures" "$HOME/empty" "$XDG_CONFIG_HOME/ShellWiz"
config=$XDG_CONFIG_HOME/ShellWiz
picture() { "$XT" still shot "$T/widgets_photos-$1.png"; }
source "$T/widgets_made_up.sh"
made_up_pictures "$HOME/pictures"
# Small ones, so that the next one is read while the fade is filmed.
python3 -I -c 'import pathlib, sys
from PIL import Image
for path in pathlib.Path(sys.argv[1]).glob("*.jpg"):
    Image.open(path).resize((600, 400)).save(path)' "$HOME/pictures"
start() { desktop; app=$!; "$XT" move 100 800 sleep 1.5; }
stop() { kill $app; wait $app 2>/dev/null; }
folder() { sed -i "s|\"folder\": [^,]*,|\"folder\": $1,|" "$config/widgets.json"; }
for size in small medium large; do
    layout "$size" photos:400:100
    folder "\"$HOME/empty\""
    start; picture "1-empty-$size"; stop
done
folder null
start; picture 2-no-folder; stop
folder "\"$HOME/gone\""
start; picture 3-gone; stop
# The interval is chosen in the edit mode, and another picture fades in.
layout large photos:400:250
start
picture 4-picture
"$XT" rclick 100 300 sleep .6 click 150 577 sleep 1.5 move 100 800; picture 5-edit
film() { "$S/film.py" "$T/widgets_photos-$1.png" 6 400 250 320 240; }
# Three choices: one interval alone may happen to mean the same picture.
choices() {
    for x in 461 560 657; do "$XT" click $x 468 sleep 1.3; done
}
film 6-fade & filming=$!; sleep .3
choices; wait $filming
picture 7-after
gsettings set org.cinnamon.desktop.interface enable-animations false; "$XT" sleep 1.5
film 8-still & filming=$!; sleep .3
choices; wait $filming
picture 9-still
"$XT" key Escape sleep 1
# A click opens the picture in the person's viewer: here a made-up one.
printf '#!/bin/sh\necho "xdg-open $*" >>"$CALLS"\n' >"$T/xdg-open"
chmod +x "$T/xdg-open"
stop
export PATH=$T:$PATH
: >"$CALLS"
start
"$XT" sleep 2 still click 560 370 sleep 4
cat "$CALLS"
tail -n 3 "$T/shell.log"
stop
grep -i panic "$T/shell.log"
