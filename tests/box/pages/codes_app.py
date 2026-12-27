#!/usr/bin/python3 -I
"""codes_app.py FOLDER: a GTK window with a text field, a password field and a
field of several lines. What is in each is written to a file of that name."""
import sys
import gi

gi.require_version('Gtk', '3.0')
from gi.repository import Gtk

folder = sys.argv[1]


def write(name, text):
    with open(f'{folder}/{name}', 'w') as file:
        file.write(text)


window = Gtk.Window(title='Codes app')
window.set_default_size(420, 260)
window.connect('destroy', Gtk.main_quit)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, margin=10)
plain = Gtk.Entry()
plain.connect('changed', lambda _: write('plain', plain.get_text()))
secret = Gtk.Entry(visibility=False, input_purpose=Gtk.InputPurpose.PASSWORD)
secret.connect('changed', lambda _: write('secret', secret.get_text()))
lines = Gtk.TextView()
lines.set_size_request(-1, 120)
buffer = lines.get_buffer()
buffer.connect('changed', lambda _: write('lines', buffer.get_text(*buffer.get_bounds(), True)))
for field in (plain, secret, lines):
    box.pack_start(field, False, False, 0)
window.add(box)
window.move(500, 250)
window.show_all()
plain.grab_focus()
Gtk.main()
