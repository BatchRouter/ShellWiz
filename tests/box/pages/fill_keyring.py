#!/usr/bin/python3 -I
"""Puts made-up entries into the keyring of the box, or lists what is there."""
import sys

import dbus

SERVICE = "org.freedesktop.secrets"
bus = dbus.SessionBus()
main = bus.get_object(SERVICE, "/org/freedesktop/secrets")
service = dbus.Interface(main, "org.freedesktop.Secret.Service")
_, session = service.OpenSession("plain", dbus.String("", variant_level=1))


def sealed(value):
    return dbus.Struct((session, dbus.ByteArray(b""), dbus.ByteArray(value), "text/plain"), signature="oayays")


def add(ring, label, attributes, value):
    properties = {
        "org.freedesktop.Secret.Item.Label": label,
        "org.freedesktop.Secret.Item.Attributes": dbus.Dictionary(attributes, signature="ss"),
    }
    collection = dbus.Interface(bus.get_object(SERVICE, ring), "org.freedesktop.Secret.Collection")
    collection.CreateItem(dbus.Dictionary(properties, signature="sv"), sealed(value), False)


def rings():
    properties = dbus.Interface(main, "org.freedesktop.DBus.Properties")
    return properties.Get("org.freedesktop.Secret.Service", "Collections")


if sys.argv[1] == "fill":
    ring = service.ReadAlias("default")
    print("default ring", ring)
    add(ring, "Mail", {"user": "anna", "server": "mail.example"}, b"a made-up mail password")
    add(ring, "https://shop.example/", {"username_value": "anna@mail.example", "signon_realm": "https://shop.example/"}, b"shop-pass-7")
    add(ring, "Chat Safe Storage", {"application": "chat"}, bytes(range(1, 17)))
    for number in range(4):
        add(ring, f"Server {number}", {"username": "root", "host": f"server{number}.example"}, b"x")
    other = dbus.Interface(main, "org.gnome.keyring.InternalUnsupportedGuiltRiddenInterface")
    label = {"org.freedesktop.Secret.Collection.Label": "Work"}
    made = other.CreateWithMasterPassword(dbus.Dictionary(label, signature="sv"), sealed(b"work"))
    add(made, "Office door", {"user": "anna"}, b"1234")
    service.Lock([made])
else:
    for ring in rings():
        items = dbus.Interface(bus.get_object(SERVICE, ring), "org.freedesktop.DBus.Properties")
        for item in items.Get("org.freedesktop.Secret.Collection", "Items"):
            about = dbus.Interface(bus.get_object(SERVICE, item), "org.freedesktop.DBus.Properties")
            print("left:", about.Get("org.freedesktop.Secret.Item", "Label"))
