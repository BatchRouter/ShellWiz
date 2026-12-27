# Super and a number: the numbers show while Super is held, a number shows the
# app and goes through its windows or starts it, and a number that the desktop
# already uses stays with the desktop.
window_manager
picture() { "$XT" shot "$T/bar_numbers-$1.png"; }
front() {
    local id=$(xprop -root _NET_ACTIVE_WINDOW | grep -o '0x[0-9a-f]*')
    echo "$1: in front: $(xprop -id "$id" WM_NAME 2>/dev/null | cut -d= -f2), workspace: $(xprop -root _NET_CURRENT_DESKTOP | cut -d= -f2)"
}
# keys NAME down|up
keys() { python3 - "$@" <<'PY'
import ctypes as C, sys
X, T = C.CDLL('libX11.so.6'), C.CDLL('libXtst.so.6')
X.XOpenDisplay.restype = C.c_void_p; X.XStringToKeysym.restype = C.c_ulong
X.XKeysymToKeycode.argtypes = [C.c_void_p, C.c_ulong]; X.XKeysymToKeycode.restype = C.c_ubyte
d = C.c_void_p(X.XOpenDisplay(None))
T.XTestFakeKeyEvent(d, X.XKeysymToKeycode(d, X.XStringToKeysym(sys.argv[1].encode())), sys.argv[2] == 'down', 0)
X.XFlush(d)
PY
}
# The desktop has Super and 2 for itself.
gsettings set org.cinnamon.desktop.keybindings.wm switch-to-workspace-right "['<Super>2']"
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
pin() { echo "{\"label\": \"$1\", \"path\": \"/usr/share/applications/$2.desktop\", \"kind\": \"App\"}"; }
echo "{\"pins\": [$(pin Twin nemo), $(pin Editor xed), $(pin Calculator org.gnome.Calculator)]}" \
    >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
desktop
for spec in Twin:2 Editor:1; do
    python3 -I "$T/bar_windows.py" $spec & "$XT" sleep .8
done
"$XT" sleep 1 move 700 300 still; front start
keys Super_L down; "$XT" sleep .15; picture 1-not-yet
"$XT" sleep .8; picture 2-numbers
keys Super_L up; "$XT" sleep .5; picture 3-gone
"$XT" key Super_L+1 sleep 1; front "super 1"
"$XT" key Super_L+1 sleep 1; front "super 1 again"
"$XT" key Super_L+1 sleep 1; front "super 1 once more"
"$XT" key Super_L+2 sleep 1; front "super 2 is the desktop's"
"$XT" key Super_L+3 sleep 2 still; front "super 3 starts"; picture 4-started
grep -i panic "$T/shell.log"
