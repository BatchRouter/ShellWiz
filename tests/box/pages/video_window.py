#!/usr/bin/python3 -I
"""video_window.py max|full|half: a window that covers the desktop, or part of it."""
import sys, gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk
window = Gtk.Window(title='Example app')
window.set_default_size(700, 500)
window.add(Gtk.Label(label='Example app'))
window.connect('destroy', Gtk.main_quit)
{'max': window.maximize, 'full': window.fullscreen, 'half': lambda: None}[sys.argv[1]]()
window.show_all()
Gtk.main()
