#!/usr/bin/python3 -I
"""clip_app.py copy TYPE=VALUE... | paste FILE: a GTK app with a window, for
Wayland or (GDK_BACKEND=x11) for X11. It copies or pastes on a key press."""
import sys
import gi

gi.require_version('Gtk', '3.0')
gi.require_version('Gdk', '3.0')
from gi.repository import Gdk, Gtk

window = Gtk.Window(title='Clipboard app')
window.set_default_size(320, 160)
window.connect('destroy', Gtk.main_quit)
mode, rest = sys.argv[1], sys.argv[2:]
values = [item.split('=', 1) for item in rest] if mode == 'copy' else []
window.connect('selection-get', lambda _, data, info, time:
               data.set(data.get_target(), 8, values[info][1].encode()))


def pressed(_, event):
    if mode == 'copy':
        # All at once and only now: under Wayland each call takes the clipboard,
        # which only the window with the keyboard may do.
        targets = [Gtk.TargetEntry.new(kind, 0, info) for info, (kind, _) in enumerate(values)]
        Gtk.selection_add_targets(window, Gdk.SELECTION_CLIPBOARD, targets)
        owned = Gtk.selection_owner_set(window, Gdk.SELECTION_CLIPBOARD, event.time)
        print('copied' if owned else 'could not copy', flush=True)
    else:
        clipboard = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
        text = clipboard.wait_for_text()
        if text is None:
            image = clipboard.wait_for_image()
            text = image and f'a picture of {image.get_width()}x{image.get_height()}'
        with open(rest[0], 'w') as file:
            file.write(text or '')
        window.destroy()


window.connect('key-press-event', pressed)
window.show_all()
Gtk.main()
