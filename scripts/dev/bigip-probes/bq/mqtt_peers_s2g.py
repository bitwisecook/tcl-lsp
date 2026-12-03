"""Slot-2 MQTT 3.1.1 peers (shipped as /var/tmp/bnc2_mq.py).
broker PORT LOG        CONNECT->CONNACK, SUBSCRIBE->SUBACK(granted qos list), PUBLISH q1->PUBACK, q2->PUBREC, PUBREL->PUBCOMP
client HOST PORT MODE  MODE sub | sub2 (two topics) | pub0 | pub1 | pub2 : connect, do it, read replies, disconnect
"""

import socket
import struct
import sys
import threading
import time


def rl(n):
    out = b""
    while True:
        b = n % 128
        n //= 128
        out += bytes([b | (0x80 if n else 0)])
        if not n:
            return out


def pkt(first, body):
    return bytes([first]) + rl(len(body)) + body


def parse(buf):
    msgs = []
    while len(buf) >= 2:
        mult, n, i = 1, 0, 1
        while i < len(buf):
            b = buf[i]
            n += (b & 127) * mult
            mult *= 128
            i += 1
            if not b & 128:
                break
        else:
            break
        if len(buf) < i + n:
            break
        msgs.append((buf[0], buf[i : i + n]))
        buf = buf[i + n :]
    return msgs, buf


def broker(port, log):
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("0.0.0.0", port))
    s.listen(5)

    def handle(c):
        buf = b""
        while True:
            try:
                d = c.recv(4096)
            except OSError:
                return
            if not d:
                return
            msgs, buf = parse(buf + d)
            for first, body in msgs:
                t = first >> 4
                with open(log, "a") as f:
                    f.write(f"RECV type={t:d} {body.hex()}\n")
                if t == 1:
                    c.sendall(b"\x20\x02\x00\x00")
                elif t == 8:
                    pid = body[:2]
                    i = 2
                    codes = b""
                    while i < len(body):
                        tl = struct.unpack(">H", body[i : i + 2])[0]
                        q = body[i + 2 + tl]
                        i += 3 + tl
                        codes += bytes([q])
                    c.sendall(pkt(0x90, pid + codes))
                elif t == 3:
                    q = (first >> 1) & 3
                    tl = struct.unpack(">H", body[:2])[0]
                    if q == 1:
                        c.sendall(pkt(0x40, body[2 + tl : 4 + tl]))
                    elif q == 2:
                        c.sendall(pkt(0x50, body[2 + tl : 4 + tl]))
                elif t == 6:
                    c.sendall(pkt(0x70, body[:2]))
                elif t == 14:
                    return

    while True:
        c, _ = s.accept()
        threading.Thread(target=handle, args=(c,), daemon=True).start()


def client(host, port, mode):
    c = socket.create_connection((host, int(port)), timeout=5)
    c.settimeout(2)
    vh = b"\x00\x04MQTT\x04\x02\x00\x3c"
    pl = b"\x00\x03bnq"
    c.sendall(pkt(0x10, vh + pl))

    def rd(label):
        try:
            print(label, c.recv(4096).hex())
        except OSError as e:
            print(label, "NONE", e)

    rd("CONNACK")
    if mode == "sub":
        c.sendall(pkt(0x82, b"\x00\x01" + b"\x00\x01t" + b"\x01"))
        rd("SUBACK")
    elif mode == "sub2":
        c.sendall(
            pkt(0x82, b"\x00\x01" + b"\x00\x01t" + b"\x01" + b"\x00\x02tt" + b"\x02")
        )
        rd("SUBACK")
    elif mode == "pub0":
        c.sendall(pkt(0x30, b"\x00\x01t" + b"hello-bnq-payload"))
    elif mode == "pub1":
        c.sendall(pkt(0x32, b"\x00\x01t\x00\x05" + b"hello-bnq-payload"))
        rd("PUBACK")
    elif mode == "pub2":
        c.sendall(pkt(0x34, b"\x00\x01t\x00\x05" + b"hello-bnq-payload"))
        rd("PUBREC")
        c.sendall(pkt(0x62, b"\x00\x05"))
        rd("PUBCOMP")
    time.sleep(0.5)
    c.sendall(b"\xe0\x00")
    c.close()


if __name__ == "__main__":
    if sys.argv[1] == "broker":
        broker(int(sys.argv[2]), sys.argv[3])
    else:
        client(sys.argv[2], sys.argv[3], sys.argv[4])
