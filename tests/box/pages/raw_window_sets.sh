# Sets of windows and rules for an app, in our own session: a set is saved,
# its windows are moved and closed, and opening it brings them back. A rule
# gives each new window of an app the same place.
size
export XDG_CURRENT_DESKTOP=Wiz:GNOME
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz" "$XDG_DATA_HOME/applications"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
echo '{"appearance": {"animations": false}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
gsettings set org.gnome.desktop.wm.preferences num-workspaces 2
libraries=$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu
for name in Notes Paper; do
    printf '#!/bin/sh\nLD_LIBRARY_PATH=%s exec %s --app-id org.made.%s --title %s --window-size-pixels 500x300 sh -c "stty -echo; exec cat"\n' \
        "$libraries" "$LABWC_ROOT/usr/bin/foot" $name $name >"$T/$name"
    chmod +x "$T/$name"
    printf '[Desktop Entry]\nType=Application\nName=%s\nIcon=text-editor\nExec=%s\n' $name "$T/$name" \
        >"$XDG_DATA_HOME/applications/org.made.$name.desktop"
done
env LD_LIBRARY_PATH="$libraries" "$S/../../window-manager/target/debug/wiz-windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
WIZ_WINDOWS=$(sed -n "s/^WIZ_WINDOWS=//p" "$T/windows.log")
export WIZ_WINDOWS
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
desk() { python3 -I "$S/desk.py" "$@"; }
at() { desk at "$@"; }
picture() { "$XT" still 2 shot "$T/sets-$1.png"; }
number() { desk list | awk -v name="'$1'" '$3 == name {print $1; exit}'; }
place() { desk ask "{\"do\":\"place\",\"id\":$(number "$1"),\"area\":[$2]}" >/dev/null; }
move() { desk ask "{\"do\":\"move_to\",\"id\":$(number "$1"),\"workspace\":$2}" >/dev/null; }
end() { desk ask "{\"do\":\"close\",\"id\":$(number "$1")}" >/dev/null; sleep .5; desk is "$1" gone; }
# A row of the menu that was opened on the middle of a header.
row() { at "$1" header | awk -v down="$2" '{print $1 + 100, $2 + down}'; }
saved() { echo "saved: $(cat "$XDG_CONFIG_HOME/ShellWiz/window-sets.json")"; }
# shellcheck disable=SC2046
steps() {
    "$XT" focus
    place Notes 100,120,700,520
    "$XT" drag $(at Paper header) 1439 400; desk is Paper right
    # The set, from the search.
    inner "$BIN" --toggle; sleep 1; "$XT" type "save the open windows" sleep 1; picture 1-save
    "$XT" key Return sleep 1; saved
    place Notes 300,300,900,700; desk is Notes corner 300,300; end Paper
    inner "$BIN" --toggle; sleep 1; "$XT" type "notes and" sleep 1; picture 2-open
    "$XT" key Return sleep 3
    desk is Notes corner 100,120; desk is Notes size 600x400; desk is Paper right; desk list
    picture 3-back

    # A rule, from the menu of the header.
    place Notes 200,80,800,480; sleep .3
    "$XT" rclick $(at Notes header) sleep .7; picture 4-menu
    "$XT" click $(row Notes 344) sleep .7; saved
    end Notes
    inner "$T/Notes" & sleep 1.5; desk is Notes corner 200,80; desk is Notes size 600x400
    inner "$T/Notes" & sleep 1.5; desk list; picture 5-two
    inner env GDK_BACKEND=wayland python3 -I "$T/asker.py" "$T" 2>"$T/asker.log" & sleep 1.5
    # From one menu to the next. It can be taken back there.
    desk ask "{\"do\": \"close\", \"id\": $(desk list | grep "'Notes'" | tail -1 | cut -d" " -f1)}"; sleep .7
    "$XT" rclick $(at Paper header) sleep .7 rclick $(at Notes header) sleep .7; picture 6-forget
    "$XT" click $(row Notes 378) sleep .7; saved
    # A question opens over the window that asks it.
    place Asker 60,430,560,830; sleep .3; touch "$T/ask"; sleep 1.5
    desk is Question over 310,630; picture 7-question
    touch "$T/done"
    inner "$BIN" --settings multitasking & sleep 2.5; picture 8-settings
}
cat >"$T/asker.py" <<'PY'
import os, sys, gi
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk
window = Gtk.Window(title="Asker", default_width=500, default_height=300)
window.show_all()
def look():
    if os.path.exists(sys.argv[1] + "/done"):
        Gtk.main_quit()
    if os.path.exists(sys.argv[1] + "/ask"):
        os.remove(sys.argv[1] + "/ask")
        question = Gtk.Dialog(title="Question", transient_for=window, default_width=300, default_height=120)
        question.show_all()
    return True
GLib.timeout_add(200, look)
Gtk.main()
PY
sleep 4
inner "$T/Notes" & sleep 1; inner "$T/Paper" & sleep 1.5
steps
grep -i panic "$T/windows.log"
echo "--- window manager"; cat "$T/windows.log"
