#!/usr/bin/python3 -I
"""A touchpad that is not there, made by the kernel for programs like this one.

It reads one movement per line: `tap [FINGERS]`, `swipe FINGERS DX DY SECONDS`
and `rest FINGERS DX DY SECONDS`, which keeps the fingers down until `lift`.
Distances are in millimeters. It says `done` after each.
"""
import fcntl, os, struct, sys, time

SYN, KEY, ABS = 0, 1, 3
SLOT, X, Y, TRACK = 0x2F, 0x35, 0x36, 0x39
TOUCH, LEFT = 0x14A, 0x110
FINGERS = {1: 0x145, 2: 0x14D, 3: 0x14E, 4: 0x14F}
# 100 by 70 millimeters, with 40 steps each.
WIDE, HIGH, STEPS = 4000, 2800, 40

ui = lambda number, size, way=1: way << 30 | size << 16 | ord("U") << 8 | number
pad = os.open("/dev/uinput", os.O_WRONLY)
for kind in (KEY, ABS):
    fcntl.ioctl(pad, ui(100, 4), kind)
for key in (TOUCH, LEFT, *FINGERS.values()):
    fcntl.ioctl(pad, ui(101, 4), key)
for axis, most, steps in ((0, WIDE, STEPS), (1, HIGH, STEPS), (SLOT, 4, 0), (X, WIDE, STEPS), (Y, HIGH, STEPS), (TRACK, 65535, 0)):
    fcntl.ioctl(pad, ui(103, 4), axis)
    fcntl.ioctl(pad, ui(4, 28), struct.pack("Hxx6i", axis, 0, 0, most, 0, 0, steps))
for prop in (0, 2):  # moves the pointer, and is one big button
    fcntl.ioctl(pad, ui(110, 4), prop)
fcntl.ioctl(pad, ui(3, 92), struct.pack("4H80sI", 0x11, 1, 1, 1, b"Test touchpad", 0))
fcntl.ioctl(pad, ui(1, 0, 0))
time.sleep(2)

number = 0


def send(*events):
    for kind, code, value in (*events, (SYN, 0, 0)):
        os.write(pad, struct.pack("llHHi", 0, 0, kind, code, value))


def down(fingers):
    global number
    events = []
    for slot in range(fingers):
        number += 1
        x, y = WIDE // 2 + (slot - fingers // 2) * 500, HIGH // 2
        events += [(ABS, SLOT, slot), (ABS, TRACK, number), (ABS, X, x), (ABS, Y, y)]
        if slot == 0:
            events += [(ABS, 0, x), (ABS, 1, y)]
    send(*events, (KEY, TOUCH, 1), (KEY, FINGERS[fingers], 1))


def move(fingers, dx, dy, seconds):
    steps = max(1, int(seconds / 0.01))
    for step in range(1, steps + 1):
        events = []
        for slot in range(fingers):
            x = WIDE // 2 + (slot - fingers // 2) * 500 + round(dx * STEPS * step / steps)
            y = HIGH // 2 + round(dy * STEPS * step / steps)
            events += [(ABS, SLOT, slot), (ABS, X, x), (ABS, Y, y)]
            if slot == 0:
                events += [(ABS, 0, x), (ABS, 1, y)]
        send(*events)
        time.sleep(0.01)


def up(fingers):
    events = [event for slot in range(fingers) for event in ((ABS, SLOT, slot), (ABS, TRACK, -1))]
    send(*events, (KEY, TOUCH, 0), (KEY, FINGERS[fingers], 0))


print("ready", flush=True)
held = 0
for line in sys.stdin:
    words = line.split()
    if not words:
        continue
    what, rest = words[0], [float(word) for word in words[1:]]
    if what == "tap":
        fingers = int(rest[0]) if rest else 1
        down(fingers)
        time.sleep(0.05)
        up(fingers)
    elif what in ("swipe", "rest"):
        fingers = int(rest[0])
        down(fingers)
        time.sleep(0.03)
        move(fingers, *rest[1:])
        if what == "rest":
            held = fingers
        else:
            up(fingers)
    elif what == "lift":
        up(held)
    print("done", flush=True)
