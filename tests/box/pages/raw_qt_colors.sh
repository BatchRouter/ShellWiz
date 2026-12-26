# A GTK, a Qt 5 and a Qt 6 window side by side, dark and then light, with what
# our own session puts in the environment. Says OK or WRONG for the colors of
# the window, the button and the text field, and for the height of the bar.
#
# Qt's own part for GTK goes before the settings file where it is installed, and
# then our colors do not arrive. So the Qt 6 here is a copy without that part
# (target/qt-root, unpacked packages), and Qt 5, whose copy is installed, is
# told a desktop name that does not ask for it. What Qt 5 does on this computer
# as it is is printed at the end. Run with LIMIT=100.
root=$S/../../target/qt-root/usr
[ -d "$root" ] || { echo "Unpack Qt into target/qt-root first."; return; }
cp -r "$root" $T/qt-usr
rm -rf $T/qt-usr/lib/*/qt6/plugins/platformthemes
libraries=$(echo $T/qt-usr/lib/*-linux-gnu)
# Stands in for the session manager, and keeps what it was given.
mkdir -p $T/fake
printf '#!/bin/sh\nenv >"%s/session-env"\n' "$T" >$T/fake/cinnamon-session
chmod +x $T/fake/cinnamon-session
gsettings set org.cinnamon.desktop.wm.preferences button-layout ':minimize,maximize,close'
gsettings set org.cinnamon.desktop.interface gtk-theme Adwaita
window_manager
/usr/libexec/csd-xsettings >"$T/xsettings.log" 2>&1 &

# app <desktop name> <kind> <x> <y>
app() {
    local desktop=$1 kind=$2 plugins=
    [ $kind != Qt6 ] || plugins=$libraries/qt6/plugins
    env "${session[@]}" XDG_CURRENT_DESKTOP=$desktop PYTHONPATH=$T/qt-usr/lib/python3/dist-packages \
        LD_LIBRARY_PATH=$libraries QT_PLUGIN_PATH=$plugins \
        python3 "$T/qt_window.py" $kind $3 $4 >>"$T/$kind.log" 2>&1 &
    started+=($!)
}

for look in dark light; do
    started=()
    mkdir -p "$XDG_CONFIG_HOME/ShellWiz" "$XDG_CONFIG_HOME/shellwiz"
    if [ $look = light ]; then
        echo light >"$XDG_CONFIG_HOME/shellwiz/look.txt"
        echo '{"appearance":{"brightness":"Light"}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
    fi
    PATH=$T/fake:$PATH "$BIN" --sign-in >"$T/sign-in.log" 2>&1
    mapfile -t session < <(grep -E '^(GTK_THEME|QT_QPA_PLATFORMTHEME|KDE_SESSION_VERSION|XDG_CONFIG_DIRS)=' "$T/session-env")
    printf '%s\n' "${session[@]}"
    # The window manager draws the bars with the theme of the settings.
    theme=$XDG_DATA_HOME/themes
    rm -rf "$theme/Box-$look"
    cp -r "$theme/ShellWiz" "$theme/Box-$look"
    gsettings set org.cinnamon.desktop.interface gtk-theme Box-$look
    sleep 1
    app X-Cinnamon GTK 40 80
    app Wiz Qt5 460 80
    app X-Cinnamon Qt6 880 80
    sleep 4
    "$XT" move 10 800 still shot "$T/qt-$look.png"
    python3 - "$T/qt-$look.png" "$XDG_DATA_HOME/themes/ShellWiz/gtk-3.0/gtk.css" $look <<'PY'
import re, subprocess, sys
from PIL import Image

picture = Image.open(sys.argv[1]).convert("RGB")
# The same colors for all three: the ones our GTK theme names.
colors = dict(re.findall(r"@define-color wiz_(\w+) #([0-9a-f]{6});", open(sys.argv[2]).read()))
look = sys.argv[3]
# What to look at, where it is inside a window, and the name of its color in the GTK theme.
spots = (("window", (15, 180), "panel"), ("button", (50, 50), "surface"), ("field", (300, 120), "bg"))
for name in ("GTK", "Qt5", "Qt6"):
    said = subprocess.run(["xwininfo", "-name", name], capture_output=True, text=True).stdout
    place = dict(line.strip().split(":", 1) for line in said.splitlines() if ":" in line)
    if "Absolute upper-left X" not in place:
        print(f"WRONG {look} {name}: no window")
        continue
    x, y = int(place["Absolute upper-left X"]), int(place["Absolute upper-left Y"])
    for what, (dx, dy), group in spots:
        seen = picture.getpixel((x + dx, y + dy))
        wanted = tuple(bytes.fromhex(colors[group]))
        right = max(abs(a - b) for a, b in zip(seen, wanted)) <= 4
        print(f"{'OK' if right else 'WRONG'} {look} {name} {what}: {seen}, ours {wanted}")
    extents = subprocess.run(["xprop", "-name", name, "_NET_FRAME_EXTENTS"], capture_output=True, text=True).stdout
    print(f"{'OK' if ', 52, ' in extents else 'WRONG'} {look} {name} bar height")
PY
    kill "${started[@]}"
    sleep 1
done

# As this computer has it: its own desktop name, and so Qt's part for GTK.
env "${session[@]}" XDG_CURRENT_DESKTOP=X-Cinnamon PYTHONPATH=$T/qt-usr/lib/python3/dist-packages \
    python3 -c '
from PyQt5.QtWidgets import QApplication
app = QApplication([])
print("Qt 5 as installed here has a window color of", app.palette().window().color().name())' 2>&1
grep -i -h "error\|panic" "$T"/*.log
