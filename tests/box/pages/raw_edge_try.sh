# How Muffin shows windows that draw their own edges in four ways, a window with
# the title bar of the window manager and one with a bar of its own.
mkdir -p "$XDG_DATA_HOME/themes/Try/gtk-3.0"
cat >"$XDG_DATA_HOME/themes/Try/gtk-3.0/gtk.css" <<'C'
@import url("resource:///org/gtk/libgtk/theme/Adwaita/gtk-contained-dark.css");
decoration { border-radius: 12px; border: none; box-shadow: 0 0 0 1px #5c87ab, 0 8px 24px rgba(0,0,0,.45); }
.ssd decoration { border: 1px solid #5c87ab; border-radius: 12px; box-shadow: none; }
headerbar, .titlebar, headerbar.default-decoration, .default-decoration.titlebar:not(headerbar), window headerbar:first-child, .background .titlebar { border: none; border-radius: 12px 12px 0 0; background: #111821; min-height: 50px; box-shadow: none; }
.csd.background { border-radius: 12px; }
C
gsettings set org.cinnamon.desktop.interface gtk-theme Try
/usr/libexec/csd-xsettings >"$OUT/xsettings.log" 2>&1 &
sleep 1
window_manager
python3 -I "$T/edge_try.py" opaque 40 40 opaque &
python3 -I "$T/edge_try.py" plain 400 40 rgba &
python3 -I "$T/edge_try.py" border 760 40 border &
python3 -I "$T/edge_try.py" extents 1100 40 extents &
python3 -I "$S/plain.py" ssd 40 320 400 300 &
python3 -I "$S/plain.py" csd 520 320 400 300 bar &
sleep 3
for w in $(xprop -root _NET_CLIENT_LIST | sed 's/.*# //; s/,//g'); do
    xprop -id "$w" WM_NAME _NET_FRAME_EXTENTS _GTK_FRAME_EXTENTS | tr '\n' ' '; echo
done
"$XT" still shot "$T/edge_try.png"
