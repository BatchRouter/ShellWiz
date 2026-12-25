# The list, the problems and the copied text. The pages for things this computer
# does not have are not in the list.
search hardware; sleep 1.5; shot list
python3 -I "$T/scroll.py" $((WX + 600)) $((WY + 400)) 40; sleep 1; shot problems
# What Copy puts on the clipboard.
python3 -I "$T/scroll.py" $((WX + 600)) $((WY + 400)) -40; sleep 1; at 271 115 1; shot copied
echo "clipboard:"
timeout 5 python3 -I -c 'import gi; gi.require_version("Gtk","3.0"); from gi.repository import Gtk,Gdk; print(Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text())'
# Without the service or the device, the search of Settings finds no page.
at 117 88 .5; "$XT" type "thunderbolt" sleep 1; shot not-here
at 117 88 .5; "$XT" key Control_L+a type "tablet" sleep 1; shot no-tablet
