"""Slot-2 helper (shipped to the traffic host as /var/tmp/bnc2_udp.py): send one DHCPv6 / RADIUS UDP datagram.
udp_peers_slot2.py dhcpv6-solicit HOST PORT | dhcpv6-relay HOST PORT | radius-auth HOST PORT | radius-acct HOST PORT
"""

import os
import socket
import struct
import sys


def opt(code, data):
    return struct.pack(">HH", code, len(data)) + data


def solicit():
    return (
        b"\x01"
        + b"\x12\x34\x56"
        + opt(1, b"\x00\x03\x00\x01\x02\x00\x00\x00\x00\x01")
        + opt(8, b"\x00\x00")
        + opt(3, struct.pack(">III", 1, 0, 0))
    )


def relay():
    return (
        b"\x0c\x00"
        + b"\x20\x01\x0d\xb8"
        + b"\x00" * 12
        + b"\xfe\x80"
        + b"\x00" * 13
        + b"\x01"
        + opt(9, solicit())
    )


def radius(code):
    attrs = bytes([1, 7]) + b"bnq01" + bytes([4, 6]) + socket.inet_aton("192.168.9.80")
    if code == 4:
        attrs += bytes([40, 6]) + struct.pack(">I", 1) + bytes([44, 6]) + b"bnq1"
    return (
        bytes([code, 7]) + struct.pack(">H", 20 + len(attrs)) + os.urandom(16) + attrs
    )


if __name__ == "__main__":
    kind, host, port = sys.argv[1], sys.argv[2], int(sys.argv[3])
    pkt = {
        "dhcpv6-solicit": solicit,
        "dhcpv6-relay": relay,
        "radius-auth": lambda: radius(1),
        "radius-acct": lambda: radius(4),
    }[kind]()
    s = socket.socket(
        socket.AF_INET6 if ":" in host else socket.AF_INET, socket.SOCK_DGRAM
    )
    s.settimeout(2)
    s.sendto(pkt, (host, port))
    try:
        print("REPLY", s.recv(2048).hex())
    except OSError as e:
        print("NOREPLY", e)
