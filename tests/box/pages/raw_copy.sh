# Copies a folder with many files on the desktop: the window that shows it, a
# pause, fewer details, and Stop. Nothing of the stopped copy may be left.
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME"
python3 -I - "$HOME/Desktop/Photos" <<'P'
import pathlib, sys
for day in range(150):
    folder = pathlib.Path(sys.argv[1], f"Day {day + 1}")
    folder.mkdir(parents=True)
    for number in range(400):
        (folder / f"IMG_{number:04}.jpeg").write_bytes(bytes([number % 251]) * 3000)
P
window_manager
desktop
# spot X Y: a place in the copy window, on the screen.
spot() {
    xwininfo -name "$(xwininfo -root -tree | grep -o '"[0-9]*% Copying files"' | head -1 | tr -d '"')" 2>/dev/null |
        awk -v x="$1" -v y="$2" '/Absolute upper-left X/{a=$4}/Absolute upper-left Y/{b=$4}/ Width/{w=$2}END{print (x<0 ? a+w+x : a+x), b+y}'
}
"$XT" click 65 258 sleep .4 key Control_L+c sleep .6 key Control_L+v sleep 1.2
"$XT" click $(spot -77 86) sleep .6 shot "$T/copy-paused.png"
"$XT" sleep 1.2 shot "$T/copy-still-paused.png"
"$XT" click $(spot 100 467) sleep .6 shot "$T/copy-less.png"
"$XT" click $(spot -36 86) sleep 1.5 shot "$T/copy-stopped.png"
find "$HOME/Desktop" -type f | wc -l
ls -A "$HOME/Desktop"
