"""Slot-2 message-routing peers (shipped to the traffic host as /var/tmp/bnc2_msg_peers.py).
sip-answer PORT LOG        TCP: answer every SIP request with 200 OK (Via/From/To/Call-ID/CSeq copied)
diameter-answer PORT LOG   TCP: answer CER with CEA, DWR with DWA, any other request with an answer (Result-Code 2001)
diameter-client HOST PORT  CER, then one app request (code 272, app 4, Destination-Realm bnq.example); prints answers
generic-client HOST PORT   send one line 'bnq-generic-msg\\n' and print any echo
echo PORT LOG              TCP: echo every received chunk back (generic message protocol)
"""

import socket
import struct
import sys
import threading


def serve(port, log, handler):
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("0.0.0.0", port))
    s.listen(8)

    def one(c):
        buf = b""
        while True:
            try:
                d = c.recv(65536)
            except OSError:
                return
            if not d:
                return
            with open(log, "a") as f:
                f.write(f"RECV {d.hex()}\n")
            buf = handler(c, buf + d)

    while True:
        c, _ = s.accept()
        threading.Thread(target=one, args=(c,), daemon=True).start()


def sip(c, buf):
    while b"\r\n\r\n" in buf:
        head, _, buf = buf.partition(b"\r\n\r\n")
        lines = head.split(b"\r\n")
        keep = [
            l
            for l in lines[1:]
            if l.split(b":")[0].lower() in (b"via", b"from", b"to", b"call-id", b"cseq")
        ]
        c.sendall(
            b"SIP/2.0 200 OK\r\n"
            + b"\r\n".join(keep)
            + b"\r\nContent-Length: 0\r\n\r\n"
        )
    return buf


def avp(code, data, flags=0x40):
    ln = 8 + len(data)
    return (
        struct.pack(">I", code)
        + bytes([flags])
        + struct.pack(">I", ln)[1:]
        + data
        + b"\x00" * ((4 - ln % 4) % 4)
    )


def diameter(c, buf):
    while len(buf) >= 20:
        ln = int.from_bytes(buf[1:4], "big")
        if len(buf) < ln:
            break
        msg, buf = buf[:ln], buf[ln:]
        flags, code = msg[4], int.from_bytes(msg[5:8], "big")
        if flags & 0x80:  # request
            app, hh, ee = msg[8:12], msg[12:16], msg[16:20]
            body = (
                avp(268, struct.pack(">I", 2001))
                + avp(264, b"peer.bnq.example")
                + avp(296, b"bnq.example")
            )
            if code == 257:
                body += (
                    avp(257, b"\x00\x01" + socket.inet_aton("192.168.9.80"))
                    + avp(266, struct.pack(">I", 0))
                    + avp(269, b"bnq", 0)
                )
            ans = (
                bytes([1])
                + struct.pack(">I", 20 + len(body))[1:]
                + bytes([flags & 0x7F])
                + msg[5:8]
                + app
                + hh
                + ee
                + body
            )
            c.sendall(ans)
    return buf


def echo(c, buf):
    c.sendall(buf)
    return b""


def dmsg(code, app, flags, hh, ee, body):
    return (
        bytes([1])
        + struct.pack(">I", 20 + len(body))[1:]
        + bytes([flags])
        + struct.pack(">I", code)[1:]
        + struct.pack(">III", app, hh, ee)
        + body
    )


def diameter_client(host, port):
    c = socket.create_connection((host, int(port)), timeout=5)
    cer = (
        avp(264, b"client.bnq.example")
        + avp(296, b"bnq.example")
        + avp(257, b"\x00\x01" + socket.inet_aton("192.168.9.80"))
        + avp(266, struct.pack(">I", 0))
        + avp(269, b"bnq", 0)
        + avp(258, struct.pack(">I", 4))
    )
    c.sendall(dmsg(257, 0, 0x80, 1, 1, cer))
    try:
        c.settimeout(3)
        print("CEA", c.recv(4096).hex())
    except OSError as e:
        print("NO-CEA", e)
    req = (
        avp(263, b"client.bnq.example;1;1")
        + avp(264, b"client.bnq.example")
        + avp(296, b"bnq.example")
        + avp(283, b"bnq.example")
        + avp(258, struct.pack(">I", 4))
        + avp(416, struct.pack(">I", 1))
        + avp(415, struct.pack(">I", 0))
    )
    c.sendall(dmsg(272, 4, 0x80, 2, 2, req))
    try:
        c.settimeout(3)
        print("ANS", c.recv(4096).hex())
    except OSError as e:
        print("NO-ANS", e)
    c.close()


def generic_client(host, port):
    c = socket.create_connection((host, int(port)), timeout=5)
    c.sendall(b"bnq-generic-msg\n")
    try:
        c.settimeout(3)
        print("ECHO", c.recv(4096))
    except OSError as e:
        print("NO-ECHO", e)
    c.close()


if __name__ == "__main__":
    if sys.argv[1] == "diameter-client":
        diameter_client(sys.argv[2], sys.argv[3])
        sys.exit()
    if sys.argv[1] == "generic-client":
        generic_client(sys.argv[2], sys.argv[3])
        sys.exit()
    serve(
        int(sys.argv[2]),
        sys.argv[3],
        {"sip-answer": sip, "diameter-answer": diameter, "echo": echo}[sys.argv[1]],
    )
