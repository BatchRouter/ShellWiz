# A window with a button and a text field at fixed places: GTK with no argument,
# Qt 5 or 6 with that number. The title and the place on the screen follow.
import sys

kind, title, x, y = sys.argv[1], sys.argv[1], int(sys.argv[2]), int(sys.argv[3])

if kind == "GTK":
    import gi

    gi.require_version("Gtk", "3.0")
    from gi.repository import Gtk

    window = Gtk.Window(title=title)
    window.set_default_size(360, 200)
    inside = Gtk.Fixed()
    window.add(inside)
    for widget, top in ((Gtk.Button(label="Button"), 30), (Gtk.Entry(), 100)):
        widget.set_size_request(300, 40)
        inside.put(widget, 30, top)
        widget.set_can_focus(False)
    window.move(x, y)
    window.show_all()
    Gtk.main()
else:
    widgets = __import__(f"PyQt{kind[-1]}.QtWidgets", fromlist=["QtWidgets"])
    app = widgets.QApplication(sys.argv[:1])
    window = widgets.QWidget()
    window.setWindowTitle(title)
    window.resize(360, 200)
    button = widgets.QPushButton("Button", window)
    button.setGeometry(30, 30, 300, 40)
    field = widgets.QLineEdit(window)
    field.setGeometry(30, 100, 300, 40)
    button.setAutoDefault(False)
    field.clearFocus()
    window.move(x, y)
    window.show()
    window.setFocus()
    getattr(app, "exec_" if kind == "Qt5" else "exec")()
