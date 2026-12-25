#!/usr/bin/python3 -I
"""Plain test windows. argv: title x y w h [dark|bar]"""
import sys, gi
gi.require_version('Gtk','3.0'); from gi.repository import Gtk, Gdk
t,x,y,w,h=sys.argv[1],*map(int,sys.argv[2:6]); kind=sys.argv[6:] 
if 'dark' in kind: Gtk.Settings.get_default().set_property('gtk-application-prefer-dark-theme',True)
win=Gtk.Window(title=t); win.set_default_size(w,h); win.set_icon_name('text-editor'); win.set_wmclass('xed','Xed')
if 'bar' in kind: b=Gtk.HeaderBar(title=t,show_close_button=True); win.set_titlebar(b)
box=Gtk.Box(orientation=1,spacing=8,margin=12); box.add(Gtk.Label(label='Some text')); box.add(Gtk.Button(label='A button')); box.add(Gtk.Entry(text='Entry')); win.add(box)
win.connect('destroy',Gtk.main_quit); win.show_all(); win.move(x,y); Gtk.main()
