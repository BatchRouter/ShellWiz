#!/usr/bin/python3 -I
"""choose_ask.py CASE: asks for a file window through the desktop portal, as
another app does, from a window of its own. Prints what came back."""
import os
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("GdkX11", "3.0")
from gi.repository import GdkX11, Gio, GLib, Gtk  # noqa: E402,F401

case = sys.argv[1]
files = os.environ["HOME"] + "/files"
V = GLib.Variant


def path(text):
    return V("ay", text.encode() + b"\0")


method, title, more = {
    "open": ("OpenFile", "Open one", {}),
    "several": ("OpenFile", "Open several", {"multiple": V("b", True)}),
    "folder": ("OpenFile", "Choose a folder", {"directory": V("b", True)}),
    "save": ("SaveFile", "Save the page", {"current_name": V("s", "page.html")}),
    "over": ("SaveFile", "Save over", {"current_name": V("s", "a.txt")}),
    "into": ("SaveFiles", "Save two", {"files": V("aay", [b"a.txt\0", b"new.txt\0"])}),
    "cancel": ("OpenFile", "Give up", {}),
    "close": ("OpenFile", "Closed from outside", {}),
    "away": ("OpenFile", "The app goes away", {}),
    "old": ("OpenFile", "The window from before", {}),
    "filter": ("OpenFile", "Only pictures", {
        "filters": V("a(sa(us))", [("Pictures", [(1, "image/*")]), ("Text", [(0, "*.TXT")])]),
    }),
    "choices": ("OpenFile", "Two\nlines \u202egnp.exe", {
        "choices": V("a(ssa(ss)s)", [
            ("enc", "Encoding", [("utf8", "UTF-8"), ("latin", "Latin 1")], "latin"),
            ("ro", "Open read-only", [], "false"),
        ]),
        "accept_label": V("s", "_Import"),
    }),
}[case]

window = Gtk.Window(title="Asker " + case)
window.set_default_size(300, 200)
window.show_all()
while Gtk.events_pending():
    Gtk.main_iteration()
parent = "x11:%x" % window.get_window().get_xid()
print("parent", parent, flush=True)

bus = Gio.bus_get_sync(Gio.BusType.SESSION)
token = "box%d" % os.getpid()
sender = bus.get_unique_name()[1:].replace(".", "_")
handle = "/org/freedesktop/portal/desktop/request/%s/%s" % (sender, token)
loop = GLib.MainLoop()


def answered(*signal):
    code, results = signal[5].unpack()
    print(case, "answered", code, {key: results[key] for key in sorted(results)}, flush=True)
    loop.quit()


bus.signal_subscribe("org.freedesktop.portal.Desktop", "org.freedesktop.portal.Request",
                     "Response", handle, None, Gio.DBusSignalFlags.NONE, answered)
options = {"handle_token": V("s", token), "current_folder": path(files), **more}
bus.call_sync("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop",
              "org.freedesktop.portal.FileChooser", method,
              V("(ssa{sv})", (parent, title, options)), None, Gio.DBusCallFlags.NONE, 10000, None)


def close():
    bus.call_sync("org.freedesktop.portal.Desktop", handle, "org.freedesktop.portal.Request",
                  "Close", None, None, Gio.DBusCallFlags.NONE, 5000, None)
    print(case, "closed by the app", flush=True)
    GLib.timeout_add_seconds(1, loop.quit)


def leave():
    print(case, "left", flush=True)
    os._exit(0)


if case == "close":
    GLib.timeout_add_seconds(4, close)
if case == "away":
    GLib.timeout_add_seconds(4, leave)
GLib.timeout_add_seconds(60, loop.quit)
loop.run()
