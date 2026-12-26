#!/usr/bin/python3 -I
"""Moves a window of another program: move_window.py NAME X Y"""
import sys, gi
gi.require_version('Gdk', '3.0'); gi.require_version('GdkX11', '3.0')
from gi.repository import Gdk, GdkX11
import subprocess, re
display = GdkX11.X11Display.get_default()
found = subprocess.run(['xwininfo', '-name', sys.argv[1]], capture_output=True, text=True).stdout
window = GdkX11.X11Window.foreign_new_for_display(display, int(re.search(r'0x[0-9a-f]+', found).group(0), 16))
window.move(int(sys.argv[2]), int(sys.argv[3]))
display.sync()
