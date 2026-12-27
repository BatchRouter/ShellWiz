# A file dragged onto a pinned app of the bar, and onto one that takes no files.
window_manager
apps=$XDG_DATA_HOME/applications
mkdir -p "$apps" "$XDG_CONFIG_HOME/ShellWiz"
printf '#!/bin/sh\nfor a in "$@"; do printf "opened [%%s]\\n" "$a"; done >>"%s"\n' "$T/opened" >"$T/opener"
chmod +x "$T/opener"
made() { printf '[Desktop Entry]\nType=Application\nName=%s\nExec=%s\nIcon=%s\n' "$1" "$2" "$3" >"$apps/$4.desktop"; }
made "Reader" "$T/opener %F" accessories-text-editor reader
made "Clockwork" "$T/opener" accessories-calculator clockwork
pin() { echo "{\"label\": \"$1\", \"path\": \"$apps/$2.desktop\", \"kind\": \"App\"}"; }
echo "{\"taskbar_pins\": [$(pin Reader reader), $(pin Clockwork clockwork)]}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
echo text >"$T/home/a file \$(x).txt"
desktop
python3 "$T/drag_source.py" "$T/home/a file \$(x).txt" >"$T/source.log" 2>&1 &
"$XT" sleep 2 still shot "$T/drop-0.png"
# onto X name: drags the file to a place on the bar, with a picture on the way.
onto() {
    "$XT" move 300 300 sleep .5 press sleep .3 move 340 340 sleep .3 move 700 700 sleep .3 move "$1" 875 sleep 1 shot "$T/drop-$2-over.png"
    "$XT" release sleep 2 shot "$T/drop-$2.png"
}
onto "${FIRST:-777}" 1
onto "${SECOND:-819}" 2
echo "opened:"
cat "$T/opened"
grep -i panic "$T/shell.log"
