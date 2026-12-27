#!/usr/bin/python3 -I
"""control.py <folder> <steps>: plays the person at the small computer.

One step per line: `wait WORD` (until the case says it), `sleep SECONDS`,
`move DX DY`, `press`, `release`, `click`, `key NAME[+NAME]`, `shot NAME`,
`say WORD` (makes a file that the case waits for), `quit`.
"""
import json, os, socket, struct, sys, time, zlib

folder, steps = sys.argv[1:3]
link = socket.socket(socket.AF_UNIX)
for _ in range(100):
    try:
        link.connect(os.path.join(folder, "control"))
        break
    except OSError:
        time.sleep(0.1)
lines = link.makefile("rw")


def ask(name, **arguments):
    lines.write(json.dumps({"execute": name, "arguments": arguments}) + "\n")
    lines.flush()
    while True:
        answer = json.loads(lines.readline())
        if "error" in answer:
            print(name, answer["error"]["desc"])
        if "return" in answer or "error" in answer:
            return


def send(*events):
    ask("input-send-event", events=list(events))


def button(down):
    send({"type": "btn", "data": {"down": down, "button": "left"}})


def shot(name):
    path = os.path.join(folder, name + ".ppm")
    ask("screendump", filename=path)
    time.sleep(0.5)
    with open(path, "rb") as file:
        kind, size, _ = (file.readline() for _ in range(3))
        width, height = map(int, size.split())
        data = file.read()
    os.remove(path)
    rows = b"".join(b"\0" + data[y * width * 3 : (y + 1) * width * 3] for y in range(height))
    part = lambda tag, body: struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body))
    with open(os.path.join(folder, name + ".png"), "wb") as file:
        head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
        file.write(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", head) + part(b"IDAT", zlib.compress(rows)) + part(b"IEND", b""))


lines.readline()
ask("qmp_capabilities")
for step in open(steps):
    words = step.split("#")[0].split()
    if not words:
        continue
    name, rest = words[0], words[1:]
    if name == "wait":
        end = time.time() + 240
        while time.time() < end:
            try:
                if rest[0] in open(os.path.join(folder, "ready.txt")).read().split():
                    break
            except OSError:
                pass
            time.sleep(0.5)
        else:
            print("Nobody said", rest[0])
    elif name == "sleep":
        time.sleep(float(rest[0]))
    elif name == "move":
        send(*({"type": "rel", "data": {"axis": axis, "value": int(by)}} for axis, by in zip("xy", rest)))
    elif name in ("press", "release"):
        button(name == "press")
    elif name == "click":
        button(True)
        time.sleep(0.1)
        button(False)
    elif name == "key":
        ask("send-key", keys=[{"type": "qcode", "data": key} for key in rest[0].split("+")])
    elif name == "shot":
        shot(rest[0])
    elif name == "say":
        open(os.path.join(folder, rest[0]), "w").close()
    elif name == "quit":
        ask("quit")
