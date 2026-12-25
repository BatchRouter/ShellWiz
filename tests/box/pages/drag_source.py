#!/usr/bin/python3
"""A small window that drags the files named after it, as a file manager does."""
import sys, pathlib, gi
gi.require_version('Gtk', '3.0'); gi.require_version('Gdk', '3.0')
from gi.repository import Gtk, Gdk
window = Gtk.Window(title='Files to drag')
box = Gtk.EventBox(); box.add(Gtk.Label(label='Drag me')); window.add(box)
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
box.drag_source_add_uri_targets()
box.connect('drag-data-get', lambda w, c, data, i, t: data.set_uris(
    [pathlib.Path(name).as_uri() for name in sys.argv[1:]]))
window.set_default_size(200, 140); window.move(200, 200); window.show_all()
Gtk.main()
