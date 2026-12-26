# The picture on the desktop shines through the taskbar and its panels: with a
# colorful, a white and a black picture, in the dark and in the light look,
# and turned off.
window_manager
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" "$HOME/pictures"
backgrounds=/usr/share/backgrounds/linuxmint-wallpapers
W=${SIZE%x*} H=${SIZE#*x}
python3 -I - "$HOME/pictures" <<'PY'
import struct, sys, zlib
def picture(name, color):
    row = b"\0" + bytes(color) * 64
    part = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    open(f"{sys.argv[1]}/{name}.png", "wb").write(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">2I5B", 64, 64, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(row * 64)) + part(b"IEND", b""))
picture("white", (255, 255, 255)); picture("black", (0, 0, 0))
PY
gsettings set org.cinnamon.desktop.background picture-options zoom
picture() { "$XT" still 1 shot "$T/depth-$name-$1.png"; }
round() {
    name=$1
    gsettings set org.cinnamon.desktop.background picture-uri "'file://$2'"
    echo "{\"appearance\": {$3\"left\": true, \"own_desktop\": true}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
    desktop; app=$!
    "$XT" sleep 1.5 move 700 300 sleep 1
    "$BIN" --toggle; sleep 1; picture start; "$BIN" --toggle; sleep .6
    "$XT" click $((W - 40)) $((H - 24)) sleep 1; picture right; "$XT" click 700 300 sleep .6
    "$BIN" --do quick 2>/dev/null; sleep 1; picture quick
    kill $app; wait $app 2>/dev/null; sleep .4
}
for case in ${CASES:-dark light white black off}; do
    case $case in
        dark) round dark "$backgrounds/${PICTURE:-mfakurian_abstract.jpg}" "" ;;
        light) round light "$backgrounds/${PICTURE:-mfakurian_abstract.jpg}" '"brightness": "Light", ' ;;
        white) round white "$HOME/pictures/white.png" "" ;;
        black) round black "$HOME/pictures/black.png" '"brightness": "Light", ' ;;
        off) round off "$backgrounds/${PICTURE:-mfakurian_abstract.jpg}" '"see_through": false, ' ;;
    esac
done
grep -i panic "$T/shell.log"
