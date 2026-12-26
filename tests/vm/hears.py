#!/usr/bin/python3 -I
"""hears.py: stands in for the shell on $WIZ_WINDOWS, asks for every edge and
prints what a finger made the window manager say."""
import json
import os
import socket

link = socket.socket(socket.AF_UNIX)
link.connect(os.environ["WIZ_WINDOWS"])
key = {"id": 1, "symbol": 0, "shift": False, "ctrl": False, "alt": False, "logo": False}
for ask in ({"do": "keys", "keys": [key]}, {"do": "edges", "on": [True] * 4}):
    link.sendall((json.dumps(ask) + "\n").encode())
for line in link.makefile("r"):
    news = json.loads(line)
    if news["is"] == "edge":
        print("edge", news["from"], "low" if news["low"] else "high", flush=True)
    elif news["is"] in ("menu", "text_touched"):
        print(news["is"], flush=True)
