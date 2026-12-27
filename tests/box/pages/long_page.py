#!/usr/bin/python3 -I
"""long_page.py FOLDER ROWS: a window with a header, a page of so many rows to
scroll through and a line that says how far one is. page.png in the folder is
the page as it has to come out."""
import random
import sys

import cairo
import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

folder, rows = sys.argv[1], int(sys.argv[2])
WIDTH = 700
random.seed(4)
words = []
for y in range(20, rows - 20, 22):
    x = 20
    while x < WIDTH - 140:
        wide = random.randint(12, 90)
        words.append((x, y, wide, random.choice((0.15, 0.3, 0.45))))
        x += wide + 9


def draw(context):
    context.set_source_rgb(0.97, 0.97, 0.95)
    context.paint()
    for x, y, wide, shade in words:
        context.set_source_rgb(shade, shade, shade + 0.1)
        context.rectangle(x, y, wide, 11)
        context.fill()


surface = cairo.ImageSurface(cairo.FORMAT_RGB24, WIDTH, rows)
draw(cairo.Context(surface))
surface.write_to_png(folder + "/page.png")

window = Gtk.Window(title="Long page")
window.set_resizable(False)
window.connect("destroy", Gtk.main_quit)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
head = Gtk.Label(label="This header stays")
head.set_size_request(-1, 44)
page = Gtk.DrawingArea()
page.set_size_request(WIDTH, rows)
page.connect("draw", lambda _, context: draw(context))
scrolled = Gtk.ScrolledWindow()
scrolled.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
scrolled.set_size_request(WIDTH, 420)
scrolled.add(page)
foot = Gtk.Label()
foot.set_size_request(-1, 26)


def moved(place):
    foot.set_text(f"{int(place.get_value())} of {rows}")


scrolled.get_vadjustment().connect("value-changed", moved)
moved(scrolled.get_vadjustment())
for part, grows in ((head, False), (scrolled, True), (foot, False)):
    box.pack_start(part, grows, grows, 0)
scrolled.connect("scroll-event", lambda _, event: print(event.direction, event.get_scroll_deltas(), flush=True))
window.add(box)
window.show_all()
Gtk.main()
