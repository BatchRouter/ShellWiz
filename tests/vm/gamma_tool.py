#!/usr/bin/env python3
"""gamma_tool.py SECONDS: a program that holds the first display through
wlr-gamma-control, gives it a table of half the light and then lets go."""
import array
import os
import socket
import struct
import sys
import time

wayland = socket.socket(socket.AF_UNIX)
wayland.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], os.environ["WAYLAND_DISPLAY"]))


def send(target, request, data=b"", files=()):
    message = struct.pack("=II", target, (8 + len(data)) << 16 | request) + data
    rights = [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array("i", files))] if files else []
    wayland.sendmsg([message], rights)


def text(value):
    raw = value.encode() + b"\0"
    return struct.pack("=I", len(raw)) + raw + bytes(-len(raw) % 4)


def events():
    """Sends a sync (new object) and gives everything that comes before it."""
    global last
    last += 1
    done, waiting = last, b""
    send(1, 0, struct.pack("=I", done))
    while True:
        while len(waiting) >= 8:
            target, word = struct.unpack_from("=II", waiting)
            length, event = word >> 16, word & 0xFFFF
            if len(waiting) < length:
                break
            data, waiting = waiting[8:length], waiting[length:]
            if target == done:
                return
            if target == 1 and event == 0:
                sys.exit(f"error: {data!r}")
            yield target, event, data
        waiting += wayland.recv(4096) or sys.exit("the window manager is gone")


send(1, 1, struct.pack("=I", 2))  # wl_display.get_registry
last = 2
offered = {}
for target, event, data in events():
    if target == 2 and event == 0:
        name, length = struct.unpack_from("=II", data)
        offered.setdefault(data[8 : 8 + length - 1].decode(), name)


def bind(interface):
    global last
    last += 1
    fields = text(interface) + struct.pack("=II", 1, last)
    send(2, 0, struct.pack("=I", offered[interface]) + fields)
    return last


output = bind("wl_output")
manager = bind("zwlr_gamma_control_manager_v1")
last += 1
control = last
send(manager, 0, struct.pack("=II", control, output))  # get_gamma_control
size = 0
for target, event, data in events():
    if target == control:
        size = struct.unpack("=I", data)[0] if event == 0 else sys.exit("refused")
table = os.memfd_create("gamma")
os.write(table, array.array("H", [step * 128 for step in range(size)] * 3).tobytes())
send(control, 0, files=[table])  # set_gamma
list(events())
print("held", size, flush=True)
time.sleep(float(sys.argv[1]))
send(control, 1)  # destroy
list(events())
print("let go")
