#!/usr/bin/python3 -I
"""pretend_greetd.py SOCKET: answers like greetd, and writes down what it is asked.

The password is "abc 123". The person "stuck" is refused before any question.
"""
import json
import os
import socket
import struct
import sys

PASSWORD = {"type": "auth_message", "auth_message_type": "secret", "auth_message": "Password: "}
DONE = {"type": "success"}


def wrong(kind):
    return {"type": "error", "error_type": kind, "description": "pretend"}


def answer(asked):
    if asked["type"] == "create_session":
        return wrong("error") if asked["username"] == "stuck" else PASSWORD
    if asked["type"] == "post_auth_message_response":
        return DONE if asked["response"] == "abc 123" else wrong("auth_error")
    return DONE


server = socket.socket(socket.AF_UNIX)
server.bind(sys.argv[1])
os.chmod(sys.argv[1], 0o600)
server.listen()
while True:
    link = server.accept()[0]
    while head := link.recv(4, socket.MSG_WAITALL):
        text = link.recv(struct.unpack("=I", head)[0], socket.MSG_WAITALL)
        print(text.decode(), flush=True)
        reply = json.dumps(answer(json.loads(text))).encode()
        link.sendall(struct.pack("=I", len(reply)) + reply)
    print("--- the sign-in screen is gone", flush=True)
