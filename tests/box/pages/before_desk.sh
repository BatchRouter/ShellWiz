mkdir -p "$HOME/Desktop/A folder" "$HOME/Documents" "$HOME/Downloads" "$HOME/Pictures" $XDG_CONFIG_HOME
D=$HOME/Desktop; echo hi > "$D/notes.md"; echo x > "$D/A very long file name that needs two lines.tar.gz"; cp /usr/share/backgrounds/linuxmint-wallpapers/jbaer_wave.jpg $D/photo.jpg
printf '[Desktop Entry]\nType=Application\nName=Calculator\nExec=gnome-calculator\nIcon=accessories-calculator\n' > $D/calc.desktop; cp $D/calc.desktop $D/stranger.desktop; chmod +x $D/calc.desktop
gsettings set org.cinnamon.desktop.background picture-uri "'file:///usr/share/backgrounds/linuxmint-wallpapers/rapciu_pearl.png'"; gsettings set org.cinnamon.desktop.background picture-options zoom
nemo-desktop > $T/nemo.log 2>&1 & sleep 2.5; $XT shot $T/desk-0.png
