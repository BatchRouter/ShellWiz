#!/usr/bin/python3 -I
"""A window that draws its own edges. argv: title x y opaque|rgba|border|extents"""
import math, sys, gi
gi.require_version('Gtk','3.0'); from gi.repository import Gtk, Gdk
import cairo
t,x,y,kind=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),sys.argv[4]
W,H,R=300,200,12
M=24 if kind=='extents' else 0
win=Gtk.Window(title=t); win.set_default_size(W+2*M,H+2*M); win.set_app_paintable(True)
if kind!='opaque': win.set_visual(win.get_screen().get_rgba_visual())
win.set_decorated(False)
def path(c,x,y,w,h,r):
    c.new_sub_path(); c.arc(x+w-r,y+r,r,-math.pi/2,0); c.arc(x+w-r,y+h-r,r,0,math.pi/2); c.arc(x+r,y+h-r,r,math.pi/2,math.pi); c.arc(x+r,y+r,r,math.pi,1.5*math.pi); c.close_path()
def draw(w,c):
    c.set_operator(cairo.OPERATOR_SOURCE); c.set_source_rgba(0,0,0,0); c.paint(); c.set_operator(cairo.OPERATOR_OVER)
    r=0 if kind=='opaque' else R
    for i in range(M):
        c.set_source_rgba(0,0,0,0.018); path(c,M-i,M-i+6,W+2*i,H+2*i-6,r+i); c.fill()
    path(c,M,M,W,H,r); c.set_source_rgb(.07,.1,.13); c.fill()
    path(c,M+.5,M+.5,W-1,H-1,max(r-.5,0)); c.set_source_rgb(.36,.53,.67); c.set_line_width(1); c.stroke()
    return False
win.connect('draw',draw); win.realize()
if kind=='border': win.get_window().set_decorations(Gdk.WMDecoration.BORDER)
if kind=='extents': win.get_window().set_shadow_width(M,M,M,M)
win.connect('destroy',Gtk.main_quit); win.show_all(); win.move(x,y); Gtk.main()
