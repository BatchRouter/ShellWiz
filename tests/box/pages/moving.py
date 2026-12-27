#!/usr/bin/python3 -I
"""A window with a square that goes back and forth and a number that counts, so
that a recording has something that moves. moving.py [WIDTH HEIGHT]"""
import sys, time, gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, GLib

width, height = (int(a) for a in sys.argv[1:3]) if len(sys.argv) > 2 else (400, 260)
start = time.monotonic()
window = Gtk.Window(title='Moving')
window.set_default_size(width, height)
area = Gtk.DrawingArea()

def draw(widget, c):
    w, h = widget.get_allocated_width(), widget.get_allocated_height()
    passed = time.monotonic() - start
    c.set_source_rgb(.1, .2, .5); c.paint()
    way = max(w - 60, 1)
    at = int(passed * 120) % (2 * way)
    c.set_source_rgb(1, .8, 0); c.rectangle(min(at, 2 * way - at), h / 2 - 30, 60, 60); c.fill()
    c.set_source_rgb(1, 1, 1); c.set_font_size(36); c.move_to(20, 50); c.show_text('%.1f' % passed)

area.connect('draw', draw)
window.add(area)
window.connect('destroy', Gtk.main_quit)
window.show_all()
window.move(120, 140)
GLib.timeout_add(66, lambda: area.queue_draw() or True)
Gtk.main()
