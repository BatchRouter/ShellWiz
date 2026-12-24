mkdir -p "$HOME/Pictures"; cp /usr/share/backgrounds/linuxmint-wallpapers/jbaer_wave.jpg "$HOME/Pictures/my holiday & sun.jpg" 2>/dev/null
printf '#!/bin/sh\necho "zenity $*" >> "$CALLS"\necho "$HOME/Pictures/my holiday & sun.jpg"\n' > $T/bin/zenity; chmod +x $T/bin/zenity
