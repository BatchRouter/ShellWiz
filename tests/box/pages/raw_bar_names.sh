# Buttons with names: three windows, then fourteen, then "when the bar is full".
# A click, the previews, the wheel and the middle button on them.
window_manager
picture() { "$XT" still shot "$T/bar_names-$1.png"; }
front() {
    local id=$(xprop -root _NET_ACTIVE_WINDOW | grep -o '0x[0-9a-f]*')
    echo "$1: in front: $(xprop -id "$id" WM_NAME 2>/dev/null | cut -d= -f2), windows: $(xprop -root _NET_CLIENT_LIST | grep -o '0x[0-9a-f]*' | wc -l)"
}
# button N: the middle button is 2, the wheel is 4 and 5.
button() { python3 - "$1" <<'PY'
import ctypes as C, sys, time
X, T = C.CDLL('libX11.so.6'), C.CDLL('libXtst.so.6')
X.XOpenDisplay.restype = C.c_void_p
d = C.c_void_p(X.XOpenDisplay(None))
for down in (1, 0):
    T.XTestFakeButtonEvent(d, int(sys.argv[1]), down, 0)
    if int(sys.argv[1]) < 4:
        X.XFlush(d); time.sleep(.08)
X.XFlush(d); time.sleep(.8)
PY
}
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
option() { echo "{\"appearance\": {\"group_windows\": \"$1\", \"middle_click\": \"Close\"}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"; }
option Never
desktop
app=$!
# Three programs, so that closing one window leaves the others.
for spec in Twin:1 Twin:1 Editor:1; do
    python3 -I "$T/bar_windows.py" $spec & "$XT" sleep .5
done
"$XT" sleep 2 move 700 300 still; picture 1-three
"$XT" move ${FIRST_TWIN:-880} 876 sleep 1.2 still; picture 2-previews; front hover
"$XT" move 700 300 sleep .8 click 880 876 sleep .8; front "click on the second button"
"$XT" move 700 300 sleep .5 move 880 876 sleep .3; button 5; front wheel
"$XT" move 700 300 sleep .5 move 880 876 sleep .3; button 2; front "middle button"; picture 3-closed-one
python3 -I "$T/bar_windows.py" Mail:5 Sheet:4 Notes:3 & more=$!
"$XT" sleep 3.5 move 700 300 still; picture 4-fourteen
kill $app; wait $app 2>/dev/null
option WhenFull
desktop
app=$!
"$XT" move 700 300 still; picture 5-full-groups
kill $more; "$XT" sleep 2 still; picture 6-room-again
kill $app; wait $app 2>/dev/null
# Dragging with names: a pin with two windows moves past a pin without any.
pin() { echo "{\"label\": \"$1\", \"path\": \"/usr/share/applications/$2.desktop\", \"kind\": \"App\"}"; }
echo "{\"appearance\": {\"group_windows\": \"Never\"}, \"pins\": [$(pin Twin nemo), $(pin Calculator org.gnome.Calculator)]}" \
    >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
desktop
python3 -I "$T/bar_windows.py" Twin:1 & "$XT" sleep 2 move 700 300 still; picture 7-pinned
"$XT" move ${HELD:-640} 876 sleep .3 press sleep .2 move 780 876 sleep .3 move ${LAND:-960} 876 sleep .5; picture 8-held
"$XT" release sleep .8 move 700 300 still; picture 9-dropped
grep -i panic "$T/shell.log"
