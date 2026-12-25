# Made-up apps and files for the cases of Start. Nothing of this computer's own
# apps is listed, apart from what Flatpak installed.
export XDG_DATA_DIRS=$T/data GSETTINGS_SCHEMA_DIR=/usr/share/glib-2.0/schemas
mkdir -p "$XDG_DATA_HOME/applications" "$XDG_CONFIG_HOME/ShellWiz" "$HOME/Documents/Trips" \
    "$HOME/foo" "$HOME/foobar"
pins=
for name in Atlas Brush Chart Dial Easel; do
    file=$XDG_DATA_HOME/applications/${name,,}.desktop
    printf '[Desktop Entry]\nType=Application\nName=%s\nExec=true\n' $name >"$file"
    pins+="{\"label\":\"$name\",\"path\":\"$file\",\"kind\":\"App\"},"
done
saved=$XDG_CONFIG_HOME/ShellWiz/desktop.json
echo "{\"pins\":[${pins%,}]}" >"$saved"
open() { "$XT" key Super_L sleep .9 still 1.5; }
close() { "$XT" key Escape sleep .3 key Escape sleep .3 key Escape sleep .6; }
