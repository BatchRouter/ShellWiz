#!/usr/bin/python3 -I
"""Prints the globals that a program from outside is shown on $WAYLAND_DISPLAY."""
import os
import socket
import struct

line = socket.socket(socket.AF_UNIX)
line.settimeout(5)
line.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY']))
# wl_display is object 1: get_registry as 2, then sync as 3, whose answer ends the list.
line.sendall(struct.pack('=III', 1, 12 << 16 | 1, 2) + struct.pack('=III', 1, 12 << 16 | 0, 3))
read = b''
while True:
    while len(read) >= 8:
        sender, word = struct.unpack_from('=II', read)
        size = word >> 16
        if len(read) < size:
            break
        body, read = read[8:size], read[size:]
        if sender == 3:
            raise SystemExit
        if sender == 2:
            _, length = struct.unpack_from('=II', body)
            print(body[8:8 + length - 1].decode())
    read += line.recv(4096) or exit(1)
