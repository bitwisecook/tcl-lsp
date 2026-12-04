#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Servers and clients for the event-order probe (`event_order.py`), run on the traffic host with python3.

Servers (each listens until killed; the probe starts them with setsid and kills them by command line):

  http PORT                 HTTP/1.1 keep-alive; text/html body with a comment and an <a> tag; /close answers
                            with `Connection: close` and closes; /abort closes without answering
  https PORT CERT KEY       the same behind TLS
  ws PORT                   HTTP Upgrade to WebSocket, then echoes each frame back unmasked
  udp-echo PORT             echoes each datagram
  sip-udp PORT | sip-tcp PORT
                            answers every SIP request with 200 OK (Via/From/To/Call-ID/CSeq copied)
  mqtt-broker PORT          CONNECT -> CONNACK, PINGREQ -> PINGRESP, PUBLISH QoS1 -> PUBACK, DISCONNECT closes
  diameter PORT             answers each request with an answer of the same command (Result-Code 2001)
  dns PORT                  answers every UDP query with one A record 192.0.2.1

Clients:

  ws-client HOST PORT       upgrade, send one masked text frame, read the echo, send close
  rst-mid HOST PORT         send half a request header, then close with SO_LINGER 0 (client RST)
  rst-mid-tls HOST PORT     the same inside a completed TLS handshake
  sip-client-udp HOST PORT | sip-client-tcp HOST PORT
                            send one OPTIONS request and print the reply's status line
  mqtt-client HOST PORT     CONNECT, PUBLISH QoS1, PINGREQ, DISCONNECT
  diameter-cer HOST PORT    one Capabilities-Exchange-Request, print the answer's command code
"""

import base64
import hashlib
import logging
import os
import socket
import ssl
import struct
import sys
import threading

HTML = (
    b"<html><head><title>bnc4</title></head><body><!-- bnc4 comment -->"
    b'<a href="/x">backend link</a><p>backend body</p></body></html>\n'
)


def serve_tcp(port, handle, wrap=None):
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("0.0.0.0", port))
    s.listen(64)
    while True:
        c, _ = s.accept()

        def run(c=c):
            try:
                if wrap:
                    c = wrap(c)
                handle(c)
            except OSError:
                logging.getLogger(__name__).debug("Network probe failed", exc_info=True)
            finally:
                try:
                    c.close()
                except OSError:
                    logging.getLogger(__name__).debug(
                        "Network probe failed", exc_info=True
                    )

        threading.Thread(target=run, daemon=True).start()


def read_head(c, buf=b""):
    while b"\r\n\r\n" not in buf:
        d = c.recv(4096)
        if not d:
            return None, b""
        buf += d
    head, rest = buf.split(b"\r\n\r\n", 1)
    return head.decode("latin-1"), rest


def http_handle(c):
    buf = b""
    while True:
        head, buf = read_head(c, buf)
        if head is None:
            return
        lines = head.split("\r\n")
        hdr = {
            l.split(":", 1)[0].strip().lower(): l.split(":", 1)[1].strip()
            for l in lines[1:]
            if ":" in l
        }
        n = int(hdr.get("content-length", "0") or 0)
        while len(buf) < n:
            d = c.recv(4096)
            if not d:
                return
            buf += d
        buf = buf[n:]
        path = lines[0].split()[1] if len(lines[0].split()) > 1 else "/"
        if path.startswith("/abort"):
            return
        close = path.startswith("/close")
        resp = (
            b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: %d\r\n%s\r\n"
            % (len(HTML), b"Connection: close\r\n" if close else b"")
        )
        c.sendall(resp + HTML)
        if close:
            return


def ws_handle(c):
    head, _ = read_head(c)
    if head is None:
        return
    hdr = {
        l.split(":", 1)[0].strip().lower(): l.split(":", 1)[1].strip()
        for l in head.split("\r\n")[1:]
        if ":" in l
    }
    if "sec-websocket-key" not in hdr:
        c.sendall(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: %d\r\n\r\n"
            % len(HTML)
            + HTML
        )
        return
    acc = base64.b64encode(
        hashlib.sha1(
            (hdr["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()
        ).digest()
    )
    c.sendall(
        b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: "
        + acc
        + b"\r\n\r\n"
    )
    while True:
        op, payload = ws_read(c)
        if op is None:
            return
        if op == 8:
            c.sendall(b"\x88\x00")
            return
        c.sendall(ws_frame(op, payload, mask=False))


def ws_frame(op, payload, mask):
    hdr = bytes([0x80 | op])
    ln = len(payload)
    mbit = 0x80 if mask else 0
    if ln < 126:
        hdr += bytes([mbit | ln])
    elif ln < 65536:
        hdr += bytes([mbit | 126]) + struct.pack(">H", ln)
    else:
        hdr += bytes([mbit | 127]) + struct.pack(">Q", ln)
    if mask:
        key = os.urandom(4)
        return hdr + key + bytes(b ^ key[i % 4] for i, b in enumerate(payload))
    return hdr + payload


def recvn(c, n):
    out = b""
    while len(out) < n:
        d = c.recv(n - len(out))
        if not d:
            return None
        out += d
    return out


def ws_read(c):
    h = recvn(c, 2)
    if h is None:
        return None, None
    op = h[0] & 15
    ln = h[1] & 127
    masked = h[1] & 128
    if ln == 126:
        ln = struct.unpack(">H", recvn(c, 2))[0]
    elif ln == 127:
        ln = struct.unpack(">Q", recvn(c, 8))[0]
    key = recvn(c, 4) if masked else None
    p = recvn(c, ln) if ln else b""
    if key:
        p = bytes(b ^ key[i % 4] for i, b in enumerate(p))
    return op, p


def ws_client(host, port):
    c = socket.create_connection((host, int(port)), timeout=5)
    key = base64.b64encode(os.urandom(16)).decode()
    c.sendall(
        (
            f"GET /ws HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n\r\n"
        ).encode()
    )
    head, _ = read_head(c)
    print("UPGRADE", (head or "").split("\r\n")[0])
    c.sendall(ws_frame(1, b"bnc4 hello", mask=True))
    op, p = ws_read(c)
    print("ECHO", op, p)
    c.sendall(ws_frame(8, b"", mask=True))
    op, p = ws_read(c)
    print("CLOSE", op)
    c.close()


def rst_mid(host, port):
    c = socket.create_connection((host, int(port)), timeout=5)
    c.sendall(b"GET /half HTTP/1.1\r\nHost: x\r\nX-Partial: yes")
    import time

    time.sleep(1)
    c.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
    c.close()
    print("RST sent")


def rst_mid_tls(host, port):
    ctx = ssl.create_default_context()
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE
    raw = socket.create_connection((host, int(port)), timeout=5)
    c = ctx.wrap_socket(raw, server_hostname=host)
    c.sendall(b"GET /half HTTP/1.1\r\nHost: x\r\nX-Partial: yes")
    import time

    time.sleep(1)
    raw.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
    raw.close()
    print("RST sent after TLS")


def udp_echo(port):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(("0.0.0.0", port))
    while True:
        d, a = s.recvfrom(65535)
        s.sendto(d, a)


def sip_reply(req):
    lines = req.decode("latin-1").split("\r\n")
    keep = [
        l
        for l in lines[1:]
        if l.split(":", 1)[0].strip().lower()
        in ("via", "from", "to", "call-id", "cseq")
    ]
    return (
        "SIP/2.0 200 OK\r\n" + "\r\n".join(keep) + "\r\nContent-Length: 0\r\n\r\n"
    ).encode()


def sip_udp(port):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(("0.0.0.0", port))
    while True:
        d, a = s.recvfrom(65535)
        if not d.startswith(b"SIP/2.0"):
            s.sendto(sip_reply(d), a)


def sip_tcp_handle(c):
    buf = b""
    while True:
        head, buf = read_head(c, buf)
        if head is None:
            return
        c.sendall(sip_reply(head.encode("latin-1") + b"\r\n\r\n"))


def sip_msg(host, port, transport):
    return (
        f"OPTIONS sip:bnc4@{host}:{port} SIP/2.0\r\nVia: SIP/2.0/{transport} 192.168.9.80:5060;branch=z9hG4bKbnc4{os.urandom(3).hex()}\r\nMax-Forwards: 70\r\n"
        f"From: <sip:a@192.168.9.80>;tag=bnc4\r\nTo: <sip:bnc4@{host}>\r\nCall-ID: bnc4-{os.urandom(4).hex()}\r\nCSeq: 1 OPTIONS\r\n"
        "Content-Length: 0\r\n\r\n"
    ).encode()


def sip_client_udp(host, port):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.settimeout(3)
    s.sendto(sip_msg(host, port, "UDP"), (host, int(port)))
    try:
        print("REPLY", s.recv(65535).split(b"\r\n")[0])
    except OSError as e:
        print("NOREPLY", e)


def sip_client_tcp(host, port):
    c = socket.create_connection((host, int(port)), timeout=5)
    c.sendall(sip_msg(host, port, "TCP"))
    try:
        print("REPLY", c.recv(65535).split(b"\r\n")[0])
    except OSError as e:
        print("NOREPLY", e)
    c.close()


def rl(n):
    out = b""
    while True:
        b = n % 128
        n //= 128
        out += bytes([b | (0x80 if n else 0)])
        if not n:
            return out


def mqtt_handle(c):
    buf = b""
    while True:
        d = c.recv(4096)
        if not d:
            return
        buf += d
        while len(buf) >= 2:
            t = buf[0] >> 4
            mult, n, i = 1, 0, 1
            while True:
                b = buf[i]
                n += (b & 127) * mult
                mult *= 128
                i += 1
                if not b & 128:
                    break
            if len(buf) < i + n:
                break
            body = buf[i : i + n]
            flags = buf[0] & 15
            buf = buf[i + n :]
            if t == 1:
                c.sendall(b"\x20\x02\x00\x00")
            elif t == 3 and (flags >> 1) & 3:
                tl = struct.unpack(">H", body[:2])[0]
                c.sendall(b"\x40\x02" + body[2 + tl : 4 + tl])
            elif t == 12:
                c.sendall(b"\xd0\x00")
            elif t == 14:
                return


def mqtt_client(host, port):
    c = socket.create_connection((host, int(port)), timeout=5)
    vh = b"\x00\x04MQTT\x04\x02\x00\x3c"
    pl = b"\x00\x04bnc4"
    c.sendall(b"\x10" + rl(len(vh + pl)) + vh + pl)
    print("CONNACK", c.recv(4).hex())
    body = b"\x00\x01t\x00\x07bnc4 hello"
    c.sendall(b"\x32" + rl(len(body)) + body)
    print("PUBACK", c.recv(4).hex())
    c.sendall(b"\xc0\x00")
    print("PINGRESP", c.recv(2).hex())
    c.sendall(b"\xe0\x00")
    c.close()


def avp(code, data, flags=0x40):
    ln = 8 + len(data)
    return (
        struct.pack(">I", code)
        + bytes([flags])
        + struct.pack(">I", ln)[1:]
        + data
        + b"\x00" * ((4 - ln % 4) % 4)
    )


def dia_msg(flags, cmd, hbh, e2e, body):
    ln = 20 + len(body)
    return (
        bytes([1])
        + struct.pack(">I", ln)[1:]
        + bytes([flags])
        + struct.pack(">I", cmd)[1:]
        + struct.pack(">III", 0, hbh, e2e)
        + body
    )


def dia_ident(host):
    return (
        avp(264, host)
        + avp(296, b"bnc4.example")
        + avp(257, b"\x00\x01" + socket.inet_aton("192.168.9.80"))
        + avp(266, struct.pack(">I", 0))
        + avp(269, b"bnc4", 0)
    )


def diameter_handle(c):
    buf = b""
    while True:
        d = c.recv(65535)
        if not d:
            return
        buf += d
        while len(buf) >= 20:
            ln = struct.unpack(">I", b"\x00" + buf[1:4])[0]
            if len(buf) < ln:
                break
            m = buf[:ln]
            buf = buf[ln:]
            if m[4] & 0x80:
                cmd = struct.unpack(">I", b"\x00" + m[5:8])[0]
                hbh, e2e = struct.unpack(">II", m[12:20])
                c.sendall(
                    dia_msg(
                        0x00,
                        cmd,
                        hbh,
                        e2e,
                        avp(268, struct.pack(">I", 2001))
                        + dia_ident(b"server.bnc4.example"),
                    )
                )


def diameter_cer(host, port):
    c = socket.create_connection((host, int(port)), timeout=5)
    c.sendall(dia_msg(0x80, 257, 1, 1, dia_ident(b"client.bnc4.example")))
    try:
        c.settimeout(3)
        r = c.recv(65535)
        print("ANSWER cmd", struct.unpack(">I", b"\x00" + r[5:8])[0], "flags", r[4])
    except OSError as e:
        print("NOREPLY", e)
    c.close()


def dns(port):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(("0.0.0.0", port))
    while True:
        d, a = s.recvfrom(65535)
        if len(d) < 12:
            continue
        q = d[12:]
        i = 0
        while i < len(q) and q[i]:
            i += 1 + q[i]
        qd = q[: i + 5]
        ans = (
            b"\xc0\x0c"
            + struct.pack(">HHIH", 1, 1, 30, 4)
            + socket.inet_aton("192.0.2.1")
        )
        s.sendto(d[:2] + b"\x81\x80" + struct.pack(">HHHH", 1, 1, 0, 0) + qd + ans, a)


def tls_wrap(cert, key):
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(cert, key)
    return lambda c: ctx.wrap_socket(c, server_side=True)


if __name__ == "__main__":
    a = sys.argv[2:]
    {
        "http": lambda: serve_tcp(int(a[0]), http_handle),
        "https": lambda: serve_tcp(int(a[0]), http_handle, tls_wrap(a[1], a[2])),
        "ws": lambda: serve_tcp(int(a[0]), ws_handle),
        "udp-echo": lambda: udp_echo(int(a[0])),
        "sip-udp": lambda: sip_udp(int(a[0])),
        "sip-tcp": lambda: serve_tcp(int(a[0]), sip_tcp_handle),
        "mqtt-broker": lambda: serve_tcp(int(a[0]), mqtt_handle),
        "diameter": lambda: serve_tcp(int(a[0]), diameter_handle),
        "dns": lambda: dns(int(a[0])),
        "ws-client": lambda: ws_client(*a),
        "rst-mid": lambda: rst_mid(*a),
        "rst-mid-tls": lambda: rst_mid_tls(*a),
        "sip-client-udp": lambda: sip_client_udp(*a),
        "sip-client-tcp": lambda: sip_client_tcp(*a),
        "mqtt-client": lambda: mqtt_client(*a),
        "diameter-cer": lambda: diameter_cer(*a),
    }[sys.argv[1]]()
