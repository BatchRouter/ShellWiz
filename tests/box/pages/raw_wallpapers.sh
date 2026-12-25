# A plain color, a picture of our own for the display and a folder in turn,
# with the fade between two of them, with and without animations.
window_manager
mkdir -p "$HOME/Desktop" "$HOME/pictures" "$XDG_CONFIG_HOME/ShellWiz"
backgrounds=/usr/share/backgrounds/linuxmint-wallpapers
cp "$backgrounds/jbaer_wave.jpg" "$HOME/pictures/one.jpg"
gsettings set org.cinnamon.desktop.background picture-uri "'file://$backgrounds/rapciu_pearl.png'"
gsettings set org.cinnamon.desktop.background picture-options zoom
chosen() { echo "$1" >"$XDG_CONFIG_HOME/ShellWiz/wallpaper.json"; }
picture() { "$XT" still shot "$T/wallpapers-$1.png"; }
# The middle of the wallpaper while the next one fades in.
film() { "$S/film.py" "$T/wallpapers-$1.png" 3 300 150 600 400; }
desktop
app=$!
"$XT" move 600 500; picture 1-system
chosen '{"mode":"color","color":[122,48,56]}'
"$XT" sleep 3; picture 2-color
chosen "{\"mode\":\"displays\",\"displays\":{\"XWAYLAND0\":\"$HOME/pictures/one.jpg\"}}"
"$XT" sleep 14; picture 3-display
chosen "{\"mode\":\"folder\",\"folder\":\"$HOME/pictures\",\"minutes\":1}"
"$XT" sleep 12; picture 4-folder
# The fade, and the same change without animations.
film fade & filming=$!; sleep .3
chosen '{"mode":"color","color":[38,82,55]}'; wait $filming
gsettings set org.cinnamon.desktop.interface enable-animations false; sleep 1
film off & filming=$!; sleep .3
chosen '{"mode":"color","color":[30,58,95]}'; wait $filming
grep -i panic "$T/shell.log"
