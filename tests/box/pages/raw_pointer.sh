# Our own mouse pointer on an X11 desktop: chosen on the page Themes, read as
# apps read it, in another accent, and given back. Says OK or WRONG. LIMIT=120
gsettings set org.cinnamon.desktop.interface cursor-theme Adwaita
window_manager
desktop
theme() { gsettings get org.cinnamon.desktop.interface cursor-theme | tr -d "'"; }
# Waits until the name of the theme looks like this.
becomes() {
    for _ in $(seq 80); do [[ $(theme) == $1 ]] && break; sleep .1; done
    [[ $(theme) == $1 ]] && echo "OK    $2: $(theme)" || echo "WRONG $2: $(theme)"
}
"$BIN" --settings themes
"$XT" sleep 2.5 move 900 500 wheel 40 sleep 1 wheel -4 sleep 1 still 3 shot "$T/$PAGE-1-card.png"
"$XT" click "705" 430 sleep .3
becomes "Wiz-dark-*" "dark is chosen"
first=$(theme)
"$XT" still 3 shot "$T/$PAGE-2-dark.png"
# As apps read it, through libXcursor.
python3 -I - "$first" <<'P'
import ctypes as C, sys
class Image(C.Structure):
    _fields_ = [(n, C.c_uint) for n in "version size width height xhot yhot delay".split()] + [("pixels", C.POINTER(C.c_uint))]
class Images(C.Structure):
    _fields_ = [("count", C.c_int), ("images", C.POINTER(C.POINTER(Image))), ("name", C.c_char_p)]
x = C.CDLL("libXcursor.so.1")
x.XcursorLibraryLoadImages.restype = C.POINTER(Images)
wrong = []
for name in ["left_ptr", "default", "hand2", "pointer", "xterm", "watch", "progress", "sb_v_double_arrow", "nwse-resize", "not-allowed", "grabbing", "zoom-in"]:
    for size in (16, 24, 48, 96):
        found = x.XcursorLibraryLoadImages(name.encode(), sys.argv[1].encode(), size)
        many = name in ("watch", "progress")
        if not found or (found.contents.count > 1) != many:
            wrong.append((name, size))
        elif not many and found.contents.images[0].contents.size != size:
            wrong.append((name, size, found.contents.images[0].contents.size))
print("WRONG" if wrong else "OK   ", "apps read every pointer", wrong)
P
echo "$(du -sk "$HOME/.icons/$first" | cut -f1) KB"
# Another accent gives another name.
echo wiz-files >"$XDG_CONFIG_HOME/shellwiz/theme.txt"
sleep 3
[[ $(theme) == Wiz-dark-* && $(theme) != "$first" ]] && echo "OK    it follows the accent: $(theme)" || echo "WRONG it keeps the accent: $(theme)"
"$XT" still 3 shot "$T/$PAGE-3-accent.png"
"$XT" click "869" 430 sleep .3
becomes "Wiz-light-*" "light is chosen"
"$XT" still 3 shot "$T/$PAGE-4-light.png"
sleep 1
[ "$(ls "$HOME/.icons" | wc -l)" = 2 ] && echo "OK    old files are removed" || echo "WRONG old files are left: $(ls "$HOME/.icons")"
"$XT" click "540" 430 sleep .3
becomes "Adwaita" "the one from before is back"
"$XT" still 3 shot "$T/$PAGE-5-back.png"
grep -i "panic\|pointer" "$T/shell.log"
echo DONE
