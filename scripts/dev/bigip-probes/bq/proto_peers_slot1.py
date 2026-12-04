#!/usr/bin/env python3
"""Slot-1 helper (shipped to the traffic host as /var/tmp/bnc1_peer.py).
server PORT          HTTP backend: /html -> text/html with comment+link; Upgrade: websocket -> 101 + frame echo
wsclient HOST PORT   send an Upgrade handshake, one masked text frame, then a close frame; print replies
"""

import base64
import hashlib
import socket
import socketserver
import struct
import sys

GUID = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
HTML = (
    b'<html><head><title>t</title></head><body><!-- bnc1 comment --><a href="http://192.168.9.80:19961/x">abc</a>'
    b"<p>abc def abc</p></body></html>"
)


def recv_frame(s):
    h = s.recv(2)
    if len(h) < 2:
        return None
    op, ln = h[0] & 0xF, h[1] & 0x7F
    masked = h[1] & 0x80
    if ln == 126:
        ln = struct.unpack(">H", s.recv(2))[0]
    mk = s.recv(4) if masked else b""
    d = b""
    while len(d) < ln:
        c = s.recv(ln - len(d))
        if not c:
            break
        d += c
    if masked:
        d = bytes(b ^ mk[i % 4] for i, b in enumerate(d))
    return op, d


class H(socketserver.StreamRequestHandler):
    def handle(self):
        while True:
            line = self.rfile.readline()
            if not line:
                return
            path = line.split()[1].decode() if len(line.split()) > 1 else "/"
            hd = {}
            while True:
                l = self.rfile.readline()
                if l in (b"\r\n", b"\n", b""):
                    break
                k, _, v = l.decode().partition(":")
                hd[k.strip().lower()] = v.strip()
            if hd.get("upgrade", "").lower() == "websocket":
                acc = base64.b64encode(
                    hashlib.sha1(hd["sec-websocket-key"].encode() + GUID).digest()
                )
                self.wfile.write(
                    b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                    b"Sec-WebSocket-Accept: " + acc + b"\r\n\r\n"
                )
                self.wfile.write(b"\x81\x05hello")
                self.wfile.flush()
                while True:
                    f = recv_frame(self.connection)
                    if not f or f[0] == 8:
                        return
                    self.wfile.write(bytes([0x80 | f[0], len(f[1])]) + f[1])
                    self.wfile.flush()
            body = (
                HTML
                if path.startswith("/html")
                else ("backend " + path + "\n").encode()
            )
            self.wfile.write(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: %d\r\n\r\n"
                % len(body)
                + body
            )
            self.wfile.flush()


def wsclient(host, port):
    s = socket.create_connection((host, port), timeout=5)
    s.sendall(
        (
            f"GET /ws HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        ).encode()
    )
    import time

    time.sleep(1)
    print(s.recv(4096))
    mk = b"\x01\x02\x03\x04"
    d = b"ping-bnc1"
    s.sendall(
        b"\x81"
        + bytes([0x80 | len(d)])
        + mk
        + bytes(b ^ mk[i % 4] for i, b in enumerate(d))
    )
    time.sleep(1)
    try:
        print(s.recv(4096))
    except OSError as e:
        print("recv", e)
    s.sendall(b"\x88\x80" + mk)
    time.sleep(0.5)


if __name__ == "__main__":
    if sys.argv[1] == "server":
        socketserver.ThreadingTCPServer.allow_reuse_address = True
        socketserver.ThreadingTCPServer(
            ("0.0.0.0", int(sys.argv[2])), H
        ).serve_forever()
    else:
        wsclient(sys.argv[2], int(sys.argv[3]))
