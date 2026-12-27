#!/usr/bin/env python3
"""Reads the gamma table of each output from the kernel, which needs no rights
over the display. Prints "none" for a card without tables, else the last entry
of red, green and blue."""
import ctypes
import fcntl
import glob
import struct


def ioctl(card, number, fields):
    size = struct.calcsize(fields[0])
    data = bytearray(struct.pack(*fields))
    fcntl.ioctl(card, (3 << 30) | (size << 16) | (ord("d") << 8) | number, data)
    return struct.unpack(fields[0], data)


with open(sorted(glob.glob("/dev/dri/card*"))[0], "rb") as card:
    # DRM_IOCTL_MODE_GETRESOURCES, twice: for the count and for the list.
    empty = ("=4Q8I",) + (0,) * 12
    count = ioctl(card, 0xA0, empty)[5]
    outputs = (ctypes.c_uint32 * count)()
    ioctl(card, 0xA0, ("=4Q8I", 0, ctypes.addressof(outputs), 0, 0, 0, count, 0, 0, 0, 0, 0, 0))
    for output in outputs:
        # DRM_IOCTL_MODE_GETCRTC
        size = ioctl(card, 0xA1, ("=Q7I68s", 0, 0, output, 0, 0, 0, 0, 0, bytes(68)))[6]
        if size < 2:
            print("none")
            continue
        tables = [(ctypes.c_uint16 * size)() for _ in range(3)]
        # DRM_IOCTL_MODE_GETGAMMA
        ioctl(card, 0xA4, ("=2I3Q", output, size, *map(ctypes.addressof, tables)))
        print(*(table[size - 1] for table in tables))
