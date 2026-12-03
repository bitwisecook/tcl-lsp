#!/usr/bin/env python3
# tcl-lsp — Copyright (C) 2026 James Deucker (bitwisecook) — SPDX: AGPL-3.0-or-later
"""Slot-3 peers for the traffic host (shipped as /var/tmp/bnc3_peers.py).

icap-server PORT [200]  minimal ICAP responder: OPTIONS -> 200 (REQMOD/RESPMOD, Allow 204, Preview), REQMOD/RESPMOD -> 204 (or, with arg 200, 200 echoing the encapsulated headers)
tds-prelogin HOST PORT  send a TDS 7.x PRELOGIN packet (type 0x12) and print the reply bytes in hex
ntlm-negotiate HOST PORT  HTTP GET carrying a dummy NTLM Type-1 (negotiate) Authorization header
"""

import base64
import logging
import os
import socket
import struct
import sys
import threading


def icap_server(port, mode200=False):
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("0.0.0.0", port))
    s.listen(20)

    def handle(c):
        buf = b""
        try:
            while True:
                while b"\r\n\r\n" not in buf:
                    d = c.recv(65536)
                    if not d:
                        return
                    buf += d
                head, buf = buf.split(b"\r\n\r\n", 1)
                meth = head.split(b" ", 1)[0].decode()
                if os.environ.get("BNC3_DEBUG"):
                    print(
                        head.decode("latin1")[:400].replace("\r\n", " | "), flush=True
                    )
                if meth == "OPTIONS":
                    r = (
                        b'ICAP/1.0 200 OK\r\nMethods: REQMOD, RESPMOD\r\nService: bnc3\r\nISTag: "bnc3"\r\n'
                        b"Allow: 204\r\nPreview: 0\r\nTransfer-Complete: *\r\nMax-Connections: 100\r\nOptions-TTL: 60\r\n"
                        b"Encapsulated: null-body=0\r\n\r\n"
                    )
                else:
                    # parse Encapsulated offsets; echo the encapsulated header block back with 200 OK (so ICAP_RESPONSE has a body to adapt)
                    enc = [
                        l
                        for l in head.split(b"\r\n")
                        if l.lower().startswith(b"encapsulated:")
                    ]
                    offs = {}
                    if enc:
                        for part in enc[0].split(b":", 1)[1].split(b","):
                            k, _, v = part.strip().partition(b"=")
                            offs[k.decode()] = int(v)
                    hk = "res-hdr" if "res-hdr" in offs else "req-hdr"
                    order = sorted(offs.values())
                    nxt = [v for v in order if v > offs.get(hk, 0)]
                    n = (nxt[0] if nxt else offs.get(hk, 0)) - offs.get(hk, 0)
                    c.settimeout(2)
                    try:
                        while len(buf) < sum(1 for _ in [0]) * (
                            max(order) if order else 0
                        ):
                            d = c.recv(65536)
                            if not d:
                                break
                            buf += d
                    except OSError:
                        logging.getLogger(__name__).debug(
                            "Network probe failed", exc_info=True
                        )
                    c.settimeout(None)
                    blob = (
                        buf[offs.get(hk, 0) : offs.get(hk, 0) + n]
                        if (enc and mode200)
                        else b""
                    )
                    if blob:
                        if hk == "res-hdr":
                            r = (
                                b'ICAP/1.0 200 OK\r\nISTag: "bnc3"\r\nEncapsulated: res-hdr=0, res-body=%d\r\n\r\n'
                                % len(blob)
                                + blob
                                + b"0\r\n\r\n"
                            )
                        else:
                            r = (
                                b'ICAP/1.0 200 OK\r\nISTag: "bnc3"\r\nEncapsulated: req-hdr=0, null-body=%d\r\n\r\n'
                                % len(blob)
                                + blob
                            )
                    else:
                        r = b'ICAP/1.0 204 No Content\r\nISTag: "bnc3"\r\nEncapsulated: null-body=0\r\n\r\n'
                    buf = b""
                c.sendall(r)
        except OSError:
            logging.getLogger(__name__).debug("Network probe failed", exc_info=True)
        finally:
            c.close()

    while True:
        c, _ = s.accept()
        threading.Thread(target=handle, args=(c,), daemon=True).start()


def tds_prelogin(host, port):
    # PRELOGIN options: VERSION(0) ENCRYPTION(1) INSTOPT(2) THREADID(3), terminator 0xff
    opts = [
        (0, b"\x0b\x00\x00\x00\x00\x00"),
        (1, b"\x02"),
        (2, b"\x00"),
        (3, b"\x00\x00\x00\x00"),
    ]
    hdr = b""
    data = b""
    off = 5 * len(opts) + 1
    for t, v in opts:
        hdr += struct.pack(">BHH", t, off + len(data), len(v))
        data += v
    body = hdr + b"\xff" + data
    pkt = struct.pack(">BBHHBB", 0x12, 1, 8 + len(body), 0, 1, 0) + body
    c = socket.create_connection((host, int(port)), timeout=5)
    c.sendall(pkt)
    try:
        print("REPLY", c.recv(4096).hex())
    except OSError as e:
        print("NOREPLY", e)
    c.close()


def ntlm_negotiate(host, port):
    t1 = (
        b"NTLMSSP\x00"
        + struct.pack("<I", 1)
        + struct.pack("<I", 0xA2088205)
        + b"\x00" * 16
    )
    req = (
        f"GET /a HTTP/1.1\r\nHost: bnc3.test\r\nAuthorization: NTLM {base64.b64encode(t1).decode()}\r\nConnection: close\r\n\r\n"
    ).encode()
    c = socket.create_connection((host, int(port)), timeout=5)
    c.sendall(req)
    try:
        print("REPLY", c.recv(2048)[:200])
    except OSError as e:
        print("NOREPLY", e)


if __name__ == "__main__":
    {
        "icap-server": lambda a: icap_server(int(a[0]), len(a) > 1 and a[1] == "200"),
        "tds-prelogin": lambda a: tds_prelogin(*a),
        "ntlm-negotiate": lambda a: ntlm_negotiate(*a),
    }[sys.argv[1]](sys.argv[2:])
