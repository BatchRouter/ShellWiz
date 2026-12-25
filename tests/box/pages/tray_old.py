# Older ways to have a tray icon.
#   tray_old.py gtk NAME COLOR   a GTK 3 status icon with a menu
#   tray_old.py plain COLOR      a bare X11 window, as very old programs do it
# Prints each click.
import ctypes as C, sys, time
if sys.argv[1]=='gtk':
    import warnings; warnings.simplefilter('ignore')
    import gi; gi.require_version('Gtk','3.0')
    from gi.repository import Gtk, GdkPixbuf, GLib
    GLib.set_prgname(sys.argv[2])
    side=32; color=bytes.fromhex(sys.argv[3])
    dot=lambda x,y: color+b'\xff' if (x-15.5)**2+(y-15.5)**2<200 else b'\0\0\0\0'
    data=GLib.Bytes.new(b''.join(dot(x,y) for y in range(side) for x in range(side)))
    icon=Gtk.StatusIcon.new_from_pixbuf(GdkPixbuf.Pixbuf.new_from_bytes(data,GdkPixbuf.Colorspace.RGB,True,8,side,side,side*4))
    icon.set_title(sys.argv[2]); icon.set_tooltip_text(sys.argv[2])
    menu=Gtk.Menu()
    for name in ('Open','Pause','Quit'):
        item=Gtk.MenuItem(label=name); menu.append(item)
        item.connect('activate',lambda _,name=name:(print('chose',name,flush=True),name=='Quit' and Gtk.main_quit()))
    menu.show_all()
    icon.connect('activate',lambda _:print(sys.argv[2],'clicked',flush=True))
    icon.connect('popup-menu',lambda i,button,time:(print(sys.argv[2],'menu',flush=True),menu.popup(None,None,Gtk.StatusIcon.position_menu,i,button,time)))
    icon.connect('button-press-event',lambda i,e:print('press',e.button,e.x_root,e.y_root,e.state,flush=True))
    icon.connect('button-release-event',lambda i,e:print('release',e.button,flush=True))
    Gtk.main()
else:
    X=C.CDLL('libX11.so.6'); X.XOpenDisplay.restype=C.c_void_p
    for f in ('XDefaultRootWindow','XCreateSimpleWindow','XInternAtom','XGetSelectionOwner'): getattr(X,f).restype=C.c_ulong
    d=C.c_void_p(X.XOpenDisplay(None)); root=X.XDefaultRootWindow(d)
    w=X.XCreateSimpleWindow(d,C.c_ulong(root),0,0,22,22,0,C.c_ulong(0),C.c_ulong(int(sys.argv[2],16)))
    X.XStoreName(d,C.c_ulong(w),b'Plain'); X.XSelectInput(d,C.c_ulong(w),C.c_long(4|8|0x20000))
    atom=lambda name: X.XInternAtom(d,name,0)
    class M(C.Structure): _fields_=[('type',C.c_int),('serial',C.c_ulong),('send',C.c_int),('d',C.c_void_p),('w',C.c_ulong),('kind',C.c_ulong),('format',C.c_int),('data',C.c_long*5)]
    class E(C.Union): _fields_=[('m',M),('type',C.c_int),('raw',C.c_int*48),('pad',C.c_long*24)]
    e=E(); e.m=M(33,0,1,d,X.XGetSelectionOwner(d,C.c_ulong(atom(b'_NET_SYSTEM_TRAY_S0'))),atom(b'_NET_SYSTEM_TRAY_OPCODE'),32,(C.c_long*5)(0,0,w,0,0))
    X.XSendEvent(d,C.c_ulong(e.m.w),0,C.c_long(0),C.byref(e)); X.XFlush(d)
    while True:
        X.XNextEvent(d,C.byref(e))
        if e.type==4: print('Plain pressed, button',e.raw[21],flush=True)
