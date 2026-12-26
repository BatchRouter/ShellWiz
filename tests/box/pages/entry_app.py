#!/usr/bin/python3 -I
"""entry_app.py FILE: a GTK app with one text field, for Wayland or
(GDK_BACKEND=x11) for X11. Whatever is in the field is written into the file."""
import sys
import gi

gi.require_version('Gtk', '3.0')
from gi.repository import Gtk

window = Gtk.Window(title='Text app')
window.set_default_size(420, 80)
window.connect('destroy', Gtk.main_quit)
entry = Gtk.Entry()


def changed(_):
    with open(sys.argv[1], 'w') as file:
        file.write(entry.get_text())


entry.connect('changed', changed)
window.add(entry)
window.show_all()
entry.grab_focus()
Gtk.main()
