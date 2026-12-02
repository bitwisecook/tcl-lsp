# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Minimal MQTT 3.1.1 and Diameter peers for the traffic host (copied there and run with python3).

proto_peers.py mqtt-broker PORT LOG        accept CONNECT (CONNACK), log PUBLISH payload hex
proto_peers.py mqtt-publish HOST PORT HEX  CONNECT, PUBLISH QoS0 topic 't' with the payload bytes, DISCONNECT
proto_peers.py raw-server PORT LOG         log every byte received (hex) per connection
proto_peers.py diameter-send HOST PORT HEX send one Diameter request whose single AVP 1 (User-Name) holds the bytes
"""

import socket, struct, sys, threading


def rl(n):
    out = b""
    while True:
        b = n % 128
        n //= 128
        out += bytes([b | (0x80 if n else 0)])
        if not n:
            return out


def mqtt_broker(port, log):
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("0.0.0.0", port))
    s.listen(5)

    def handle(c):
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
                buf = buf[i + n :]
                if t == 1:
                    c.sendall(b"\x20\x02\x00\x00")
                elif t == 3:
                    tl = struct.unpack(">H", body[:2])[0]
                    with open(log, "a") as f:
                        f.write(
                            "PUBLISH topic=%s payload=%s\n"
                            % (body[2 : 2 + tl].decode(), body[2 + tl :].hex())
                        )
                elif t == 14:
                    c.close()
                    return

    while True:
        c, _ = s.accept()
        threading.Thread(target=handle, args=(c,), daemon=True).start()


def mqtt_publish(host, port, hexs):
    c = socket.create_connection((host, int(port)), timeout=5)
    vh = b"\x00\x04MQTT\x04\x02\x00\x3c"
    pl = b"\x00\x03bnq"
    c.sendall(b"\x10" + rl(len(vh + pl)) + vh + pl)
    print("CONNACK", c.recv(4).hex())
    body = b"\x00\x01t" + bytes.fromhex(hexs)
    c.sendall(b"\x30" + rl(len(body)) + body)
    c.sendall(b"\xe0\x00")
    c.close()
    print("SENT", hexs)


def raw_server(port, log):
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("0.0.0.0", port))
    s.listen(5)
    while True:
        c, _ = s.accept()
        data = b""
        c.settimeout(3)
        try:
            while True:
                d = c.recv(4096)
                if not d:
                    break
                data += d
        except OSError:
            pass
        with open(log, "a") as f:
            f.write("RECV %s\n" % data.hex())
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


def diameter_send(host, port, hexs):
    """A Capabilities-Exchange-Request with the mandatory AVPs, plus User-Name (1) holding the test bytes."""
    body = (
        avp(264, b"client.bnq.example")
        + avp(296, b"bnq.example")
        + avp(257, b"\x00\x01" + socket.inet_aton("192.168.9.80"))
        + avp(266, struct.pack(">I", 0))
        + avp(269, b"bnq", 0)
        + avp(1, bytes.fromhex(hexs))
    )
    ln = 20 + len(body)
    msg = (
        bytes([1])
        + struct.pack(">I", ln)[1:]
        + bytes([0x80])
        + struct.pack(">I", 257)[1:]
        + struct.pack(">III", 0, 1, 1)
        + body
    )
    c = socket.create_connection((host, int(port)), timeout=5)
    c.sendall(msg)
    try:
        c.settimeout(3)
        print("REPLY", c.recv(4096).hex())
    except OSError as e:
        print("NOREPLY", e)
    c.close()
    print("SENT", msg.hex())


def tls_hello(host, port, namehex):
    """Send one TLS 1.2 ClientHello whose server_name extension carries the given bytes, print what comes back."""
    import os

    name = bytes.fromhex(namehex)
    sni = (
        struct.pack(">H", len(name) + 3) + b"\x00" + struct.pack(">H", len(name)) + name
    )
    exts = (
        struct.pack(">HH", 0, len(sni))
        + sni
        + struct.pack(">HH", 10, 4)
        + struct.pack(">H", 2)
        + b"\x00\x17"
        + struct.pack(">HH", 11, 2)
        + b"\x01\x00"
        + struct.pack(">HH", 13, 8)
        + struct.pack(">H", 6)
        + b"\x04\x01\x05\x01\x08\x04"
    )
    ciphers = b"\xc0\x2f\xc0\x30\x00\x9c\x00\x2f"
    body = (
        b"\x03\x03"
        + os.urandom(32)
        + b"\x00"
        + struct.pack(">H", len(ciphers))
        + ciphers
        + b"\x01\x00"
        + struct.pack(">H", len(exts))
        + exts
    )
    hs = b"\x01" + struct.pack(">I", len(body))[1:] + body
    rec = b"\x16\x03\x01" + struct.pack(">H", len(hs)) + hs
    c = socket.create_connection((host, int(port)), timeout=5)
    c.sendall(rec)
    try:
        c.settimeout(3)
        d = c.recv(64)
        print("REPLY", d[:6].hex(), len(d))
    except OSError as e:
        print("NOREPLY", e)
    c.close()
    print("SENT server_name", namehex)


if __name__ == "__main__":
    f = {
        "mqtt-broker": lambda a: mqtt_broker(int(a[0]), a[1]),
        "mqtt-publish": lambda a: mqtt_publish(*a),
        "raw-server": lambda a: raw_server(int(a[0]), a[1]),
        "diameter-send": lambda a: diameter_send(*a),
        "tls-hello": lambda a: tls_hello(*a),
    }
    f[sys.argv[1]](sys.argv[2:])
