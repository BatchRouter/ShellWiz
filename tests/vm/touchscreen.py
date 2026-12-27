#!/usr/bin/python3 -I
"""A touch screen that is not there, made by the kernel for programs like this
one. It is as large as the screen of the small computer.

It reads one movement per line: `tap X Y`, `swipe X Y X2 Y2 SECONDS` and
`hold X Y X2 Y2 SECONDS`, which keeps the finger down until `lift`. Places are
pixels of the screen. It says `done` after each.
"""
import fcntl, os, struct, sys, time

SYN, KEY, ABS = 0, 1, 3
SLOT, X, Y, TRACK = 0x2F, 0x35, 0x36, 0x39
TOUCH = 0x14A
WIDE, HIGH = 1280, 800

ui = lambda number, size, way=1: way << 30 | size << 16 | ord("U") << 8 | number
screen = os.open("/dev/uinput", os.O_WRONLY)
for kind in (KEY, ABS):
    fcntl.ioctl(screen, ui(100, 4), kind)
fcntl.ioctl(screen, ui(101, 4), TOUCH)
for axis, most in ((0, WIDE - 1), (1, HIGH - 1), (SLOT, 4), (X, WIDE - 1), (Y, HIGH - 1), (TRACK, 65535)):
    fcntl.ioctl(screen, ui(103, 4), axis)
    fcntl.ioctl(screen, ui(4, 28), struct.pack("Hxx6i", axis, 0, 0, most, 0, 0, 4))
fcntl.ioctl(screen, ui(110, 4), 1)  # it is touched where it shows
fcntl.ioctl(screen, ui(3, 92), struct.pack("4H80sI", 0x06, 1, 2, 1, b"Test touch screen", 0))
fcntl.ioctl(screen, ui(1, 0, 0))
time.sleep(2)

number = 0


def send(*events):
    for kind, code, value in (*events, (SYN, 0, 0)):
        os.write(screen, struct.pack("llHHi", 0, 0, kind, code, value))


def place(x, y):
    return [(ABS, X, x), (ABS, Y, y), (ABS, 0, x), (ABS, 1, y)]


def down(x, y):
    global number
    number += 1
    send((ABS, SLOT, 0), (ABS, TRACK, number), *place(x, y), (KEY, TOUCH, 1))


def move(x, y, x2, y2, seconds):
    steps = max(1, int(seconds / 0.01))
    for step in range(1, steps + 1):
        send(*place(x + (x2 - x) * step // steps, y + (y2 - y) * step // steps))
        time.sleep(0.01)


def up():
    send((ABS, TRACK, -1), (KEY, TOUCH, 0))


print("ready", flush=True)
for line in sys.stdin:
    words = line.split()
    if not words:
        continue
    what, rest = words[0], words[1:]
    if what == "tap":
        down(int(rest[0]), int(rest[1]))
        time.sleep(0.08)
        up()
    elif what in ("swipe", "hold"):
        places = [int(word) for word in rest[:4]]
        down(*places[:2])
        time.sleep(0.03)
        move(*places, float(rest[4]))
        if what == "swipe":
            up()
    elif what == "lift":
        up()
    print("done", flush=True)
