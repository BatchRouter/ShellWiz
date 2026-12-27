# Only the pretend scanner of the scanning library, made slow enough to be seen.
# Looking for it is made slow too.
mkdir -p "$T/sane" "$T/zenity" "$HOME/Documents/Letters"
echo test > "$T/sane/dll.conf"
cat > "$T/sane/test.conf" <<CONF
number_of_devices 2
mode Gray
resolution 50.0
test-picture "Color pattern"
read-limit true
read-limit-size 32768
read-delay true
read-delay-duration 60000
geometry_min 0.0
geometry_max 200.0
geometry_quant 1.0
CONF
export SANE_CONFIG_DIR=$T/sane
printf '#!/bin/sh\necho "zenity $*" >> "$CALLS"\necho "$HOME/Documents/Letters"\n' > "$T/zenity/zenity"
chmod +x "$T/zenity/zenity"
# Looking takes a while, as with scanners on a network.
printf '#!/bin/sh\ncase $1 in --formatted*) sleep 4 ;; esac\nexec /usr/bin/scanimage "$@"\n' > "$T/zenity/scanimage"
chmod +x "$T/zenity/scanimage"
export PATH=$T/zenity:$PATH
