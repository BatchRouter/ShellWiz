# Files dragged from the desktop into the window of another app, and onto one
# that takes none. The files stay where they are.
window_manager
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME"
echo one >"$HOME/Desktop/a b.txt"
echo two >"$HOME/Desktop/c.txt"
cat >"$T/target.py" <<'PY'
import sys, gi
gi.require_version('Gtk', '3.0'); gi.require_version('Gdk', '3.0')
from gi.repository import Gtk, Gdk
def window(name, x, takes):
    top = Gtk.Window(title=name); top.add(Gtk.Label(label=name))
    top.set_default_size(260, 200); top.move(x, 250); top.show_all()
    if takes:
        top.drag_dest_set(Gtk.DestDefaults.ALL, [], Gdk.DragAction.COPY | Gdk.DragAction.MOVE)
        top.drag_dest_add_uri_targets()
        top.connect('drag-data-received', lambda w, c, x, y, data, i, t:
            print('received', [u.split('/home/')[-1] for u in data.get_uris()], flush=True))
window('Takes files', 400, True)
window('Takes nothing', 800, False)
Gtk.main()
PY
python3 "$T/target.py" >"$T/target.log" 2>&1 &
# A pinned app of the taskbar, which takes drops as our own windows do.
apps=$XDG_DATA_HOME/applications
mkdir -p "$apps" "$XDG_CONFIG_HOME/ShellWiz"
printf '#!/bin/sh\nfor a in "$@"; do printf "opened [%%s]\\n" "${a##*/}"; done >>"%s"\n' "$T/opened" >"$T/opener"
chmod +x "$T/opener"
printf '[Desktop Entry]\nType=Application\nName=Reader\nExec=%s %%F\nIcon=accessories-text-editor\n' "$T/opener" >"$apps/reader.desktop"
echo "{\"taskbar_pins\": [{\"label\": \"Reader\", \"path\": \"$apps/reader.desktop\", \"kind\": \"App\"}]}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
desktop
picture() { "$XT" still shot "$T/drag-$1.png"; }
there() { echo "$1: $(ls "$HOME/Desktop" | tr '\n' ',') received: $(grep -c received "$T/target.log")"; }
picture 0-start
# Onto one file, then both selected. "a b.txt" lies below Home and Trash.
"$XT" move 64 255 sleep .2 press sleep .2 move 100 260 sleep .3 move 520 340 sleep 1 shot "$T/drag-1-over.png" release sleep 1.5 shot "$T/drag-2-dropped.png"; there one
"$XT" click 200 700 sleep .3 key Control_L+a sleep .3
"$XT" move 64 255 sleep .2 press sleep .2 move 100 260 sleep .3 move 520 340 sleep 1 release sleep 1.5; there both
"$XT" click 200 700 sleep .3
"$XT" move 64 359 sleep .2 press sleep .2 move 100 360 sleep .3 move 920 340 sleep 1 shot "$T/drag-3-refused.png" release sleep 1.5
picture 4-after; there refused
"$XT" move 64 359 sleep .2 press sleep .2 move 100 360 sleep .3 move 520 340 sleep .8 key Escape sleep .3 release sleep 1; there "given up"
"$XT" move 64 359 sleep .2 press sleep .2 move 100 360 sleep .3 move ${PIN:-819} 875 sleep 1 shot "$T/drag-6-on-taskbar.png" release sleep 2; there "on the taskbar"
cat "$T/opened"
# And the desktop's own drag still works.
"$XT" move 64 359 sleep .2 press sleep .2 move 100 360 sleep .3 move 280 700 sleep .5 release sleep 1; picture 5-moved
cat "$T/target.log"
cat "$XDG_CONFIG_HOME/ShellWiz/desktop-icons.json"; echo
grep -iE "panic|Dragging" "$T/shell.log"
