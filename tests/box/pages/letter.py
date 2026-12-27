#!/usr/bin/python3 -I
"""A window at a fixed place with a made-up letter in it, dark with `dark`."""
import sys
import gi

gi.require_version('Gtk', '3.0')
gi.require_version('Gdk', '3.0')
from gi.repository import Gdk, Gtk

TEXT = """Meeting notes for Thursday, 14:30
Call +1 (555) 010-7788 or write to
anna.lind@example.org about order #A-20417.

Total: 1,249.50 EUR (25% off)
Vi ses på torsdag, hälsar Åsa och Örjan"""
dark = 'dark' in sys.argv
style = Gtk.CssProvider()
colors = '#15181d; color: #d6dbe2' if dark else '#ffffff; color: #222222'
style.load_from_data(f'* {{ background: {colors}; font: 14px "DejaVu Sans"; }}'.encode())
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), style, 800)
window = Gtk.Window(title='Letter')
window.set_decorated(False)
window.set_default_size(480, 170)
window.add(Gtk.Label(label=TEXT, xalign=0, margin=14))
window.connect('destroy', Gtk.main_quit)
window.move(60, 60)
window.show_all()
Gtk.main()
