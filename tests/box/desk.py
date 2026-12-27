#!/usr/bin/python3 -I
"""desk.py: asks our own window manager, over the socket named by $WIZ_WINDOWS.

list             every window: number, name, place and state
at NAME PLACE    a point in a window, as "X Y": header, close, maximize,
                 minimize, corner, right (the edge) or middle
is NAME WHAT...  checks a window and says so: left, right, top, whole, free,
                 size WxH, wider, minimized, maximized, gone, active, front, back,
                 tall, corner X,Y, over X,Y
ask JSON         sends one request
workspace NUMBER whether that one, counted from 0, is shown within 5 seconds
locked STATE     whether the screen is locked is true or false within 5 seconds
"""
import json
import os
import socket
import sys
import time


def connect():
    link = socket.socket(socket.AF_UNIX)
    link.settimeout(5)
    link.connect(os.environ["WIZ_WINDOWS"])
    return link, link.makefile("r")


def desk():
    _, lines = connect()
    for line in lines:
        news = json.loads(line)
        if news["is"] == "desk":
            return news


def find(now, name):
    return next((w for w in now["windows"] if name.lower() in (w["title"] + w["app"]).lower()), None)


def point(window, place):
    left, top, right, bottom = window["area"]
    line = top + 26
    return {
        "header": ((left + right) // 2, line),
        "close": (right - 27, line),
        "maximize": (right - 67, line),
        "minimize": (right - 107, line),
        "corner": (right + 1, bottom + 1),
        "right": (right + 1, (top + bottom) // 2),
        "middle": ((left + right) // 2, (top + bottom) // 2),
    }[place]


def check(now, name, what, more):
    window = find(now, name)
    if what == "gone":
        return window is None
    if window is None:
        return False
    left, top, right, bottom = window["area"]
    free = next(s for s in now["screens"] if s["primary"])["free"]
    middle = (free[0] + free[2]) // 2
    near = lambda a, b: abs(a - b) <= 8
    spot = [int(n) for n in more[0].split(",")] if what in ("corner", "over") else None
    whole = near(top, free[1]) and near(bottom, free[3])
    return {
        "left": lambda: whole and near(left, free[0]) and near(right, middle),
        "right": lambda: whole and near(left, middle) and near(right, free[2]),
        "whole": lambda: whole and near(left, free[0]) and near(right, free[2]),
        "free": lambda: not whole,
        "size": lambda: f"{right - left}x{bottom - top}" == more[0],
        "wider": lambda: right - left > int(more[0]),
        "minimized": lambda: window["minimized"],
        "maximized": lambda: window["maximized"],
        "active": lambda: now["active"] == window["id"],
        "front": lambda: now["windows"][-1]["id"] == window["id"],
        "back": lambda: now["windows"][0]["id"] == window["id"],
        "tall": lambda: whole and not near(left, free[0]) and not near(right, free[2]),
        "corner": lambda: near(left, spot[0]) and near(top, spot[1]),
        "over": lambda: left <= spot[0] <= right and top <= spot[1] <= bottom,
    }[what]()


def main(what, *rest):
    if what == "ask":
        link, lines = connect()
        lines.readline()
        link.sendall((rest[0] + "\n").encode())
        time.sleep(0.3)
    elif what == "list":
        now = desk()
        for w in now["windows"]:
            state = [name for name in ("minimized", "maximized", "fullscreen", "on_top", "stuck") if w[name]]
            state += ["active"] if now["active"] == w["id"] else []
            print(w["id"], w["app"], repr(w["title"]), *w["area"], *state)
    elif what == "at":
        window = find(desk(), rest[0])
        print(*(point(window, rest[1]) if window else (0, 0)))
    elif what == "locked":
        for _ in range(25):
            if desk()["locked"] == (rest[0] == "true"):
                return
            time.sleep(0.2)
        sys.exit(1)
    elif what == "workspace":
        for _ in range(25):
            if desk()["workspace"] == int(rest[0]):
                return
            time.sleep(0.2)
        sys.exit(1)
    elif what == "is":
        # Movements take a moment.
        for _ in range(30):
            now = desk()
            if check(now, rest[0], rest[1], rest[2:]):
                print("OK  ", *rest)
                return
            time.sleep(0.1)
        print("WRONG", *rest, find(now, rest[0]))


main(*sys.argv[1:])
