#!/usr/bin/env python3
"""night_link.py night|sign_out: says one thing to the window manager, as the
shell does. The night lasts the whole day; its answer is printed."""
import json
import os
import socket
import sys
import time

link = socket.socket(socket.AF_UNIX)
link.connect(os.environ["WIZ_WINDOWS"])
night = {"do": "night", "on": True, "sunset": False, "from": 0, "until": 0, "warmth": 3000}
say = night if sys.argv[1] == "night" else {"do": sys.argv[1]}
link.sendall((json.dumps(say) + "\n").encode())
if say is night:
    for line in link.makefile("r"):
        if json.loads(line)["is"] == "tint":
            print(line.strip())
            break
else:
    time.sleep(1)
