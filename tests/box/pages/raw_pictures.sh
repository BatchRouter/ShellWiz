# Our own pictures: the card and a click on it, three of them as the desktop,
# two displays of different size and light by day while it changes. Run it with
# LIMIT=150, and with LOOK=light for the card in the light look.
window_manager
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME/ShellWiz"
echo a >"$HOME/Desktop/notes.txt"
own=$XDG_CONFIG_HOME/ShellWiz/wallpaper.json
gsettings set org.cinnamon.desktop.background picture-uri \
    "'file:///usr/share/backgrounds/linuxmint-wallpapers/rapciu_pearl.png'"
gsettings set org.cinnamon.desktop.background picture-options zoom
chosen() { echo "{\"mode\":\"ours\",\"ours\":\"$1\"}" >"$own"; }
picture() { "$XT" move 700 500 still 4 shot "$T/pictures-$1.png"; }
desktop
"$BIN" --settings desktop
sleep 3
"$XT" move 720 500 sleep .3 wheel 5 sleep 1
"$XT" sleep 6 shot "$T/pictures-1-card.png"
# The second one in the first row.
"$XT" click 678 625 sleep 3 shot "$T/pictures-2-clicked.png"
echo "saved: $(tr -d ' \n' <"$own")"
"$XT" move 720 500 sleep .3 wheel 3 sleep 2 shot "$T/pictures-2-second-row.png"
"$XT" key Alt_L+F4 sleep 1.5
picture 3-chosen
[ -n "$LOOK" ] && return 0
for name in aurora lake; do chosen $name; sleep 4; picture "4-$name"; done
# Two displays of different size, cut out of the one screen of the box.
output=$(xrandr | awk '/ connected/{print $1; exit}')
xrandr --setmonitor '*Left' 900/254x900/238+0+0 "$output"
xrandr --setmonitor Right 540/143x675/179+900+0 none
chosen orbit; sleep 6; picture 5-two
xrandr --delmonitor Right
xrandr --delmonitor Left
# Light by day: the hour begins while the desktop is watched.
hour=$(date +%-H)
day() {
    echo "{\"appearance\":{\"brightness\":\"Day\",\"light_from\":$1,\"light_until\":$2}}" \
        >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
}
chosen lake
day $(((hour + 2) % 24)) $(((hour + 3) % 24)); sleep 5; picture 6-night
"$S/film.py" "$T/pictures-7-day.png" 9 300 0 1140 840 & filming=$!
day 0 24; wait $filming
picture 8-day
gsettings set org.cinnamon.desktop.interface enable-animations false
sleep 2
"$S/film.py" "$T/pictures-9-still.png" 9 300 0 1140 840 & filming=$!
day $(((hour + 2) % 24)) $(((hour + 3) % 24)); wait $filming
grep -i "panic\|picture" "$T/shell.log"
