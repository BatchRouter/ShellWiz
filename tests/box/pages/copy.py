#!/usr/bin/python3 -I
"""copy.py TYPE=VALUE...: holds these on the clipboard of $DISPLAY until something
else is copied, like another program. A value @FILE is the content of that file.
Large ones are handed over in parts."""
import ctypes as C, sys
X = C.CDLL('libX11.so.6')
X.XOpenDisplay.restype = C.c_void_p
for name in ('XDefaultRootWindow', 'XCreateSimpleWindow', 'XInternAtom', 'XGetSelectionOwner'):
    getattr(X, name).restype = C.c_ulong
d = C.c_void_p(X.XOpenDisplay(None))
U = C.c_ulong
atom = lambda n: X.XInternAtom(d, n.encode(), 0)
offered = {}
for pair in sys.argv[1:]:
    name, value = pair.split('=', 1)
    offered[atom(name)] = open(value[1:], 'rb').read() if value.startswith('@') else value.encode()
w = U(X.XCreateSimpleWindow(d, U(X.XDefaultRootWindow(d)), 0, 0, 1, 1, 0, U(0), U(0)))
clipboard, targets, incr = U(atom('CLIPBOARD')), atom('TARGETS'), atom('INCR')
X.XSetSelectionOwner(d, clipboard, w, U(0))
PART = 1 << 16

class Asked(C.Structure):
    _fields_ = [('type', C.c_int), ('serial', U), ('send', C.c_int), ('display', C.c_void_p), ('owner', U),
                ('requestor', U), ('selection', U), ('target', U), ('property', U), ('time', U)]
class Told(C.Structure):
    _fields_ = [('type', C.c_int), ('serial', U), ('send', C.c_int), ('display', C.c_void_p),
                ('requestor', U), ('selection', U), ('target', U), ('property', U), ('time', U)]
class Changed(C.Structure):
    _fields_ = [('type', C.c_int), ('serial', U), ('send', C.c_int), ('display', C.c_void_p),
                ('window', U), ('atom', U), ('time', U), ('state', C.c_int)]

def put(to, place, kind, fmt, data, count):
    X.XChangeProperty(d, U(to), U(place), U(kind), fmt, 0, data, count)

parts = {}
event = (C.c_long * 24)()
while True:
    X.XNextEvent(d, event)
    kind = C.cast(event, C.POINTER(C.c_int))[0]
    if kind == 29:  # SelectionClear
        break
    if kind == 28:  # PropertyNotify: the last part was taken
        e = C.cast(event, C.POINTER(Changed)).contents
        key = (e.window, e.atom)
        if e.state == 1 and key in parts:
            target, data, at = parts[key]
            part = data[at:at + PART]
            put(e.window, e.atom, target, 8, part, len(part))
            if part:
                parts[key] = (target, data, at + PART)
            else:
                del parts[key]
            X.XFlush(d)
        continue
    if kind != 30:  # SelectionRequest
        continue
    e = C.cast(event, C.POINTER(Asked)).contents
    done = e.property
    if e.target == targets:
        all = (U * (len(offered) + 1))(targets, *offered)
        put(e.requestor, e.property, 4, 32, all, len(all))
    elif e.target in offered:
        data = offered[e.target]
        if len(data) > PART:
            X.XSelectInput(d, U(e.requestor), C.c_long(1 << 22))
            size = (U * 1)(len(data))
            put(e.requestor, e.property, incr, 32, size, 1)
            parts[(e.requestor, e.property)] = (e.target, data, 0)
        else:
            put(e.requestor, e.property, e.target, 8, data, len(data))
    else:
        done = 0
    told = Told(31, 0, 1, d, e.requestor, e.selection, e.target, done, e.time)
    full = (C.c_long * 24)()
    C.memmove(full, C.byref(told), C.sizeof(told))
    X.XSendEvent(d, U(e.requestor), 0, C.c_long(0), full)
    X.XFlush(d)
