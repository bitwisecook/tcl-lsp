# SPDX-License-Identifier: AGPL-3.0-or-later
"""STATE-8 follow-up: CLIENT_CLOSED / SERVER_CLOSED order for an attached TCP flow.

TCP-only virtual (`tcp` profile only), pool -> raw TCP marker backend on the
client host, SNAT automap. The rule keeps a connection-local event sequence and
the client port as connection marker, and logs CLIENT_ACCEPTED,
SERVER_CONNECTED, SERVER_CLOSED and CLIENT_CLOSED.

Rows (each on a fresh connection; payload `MK<row><rep>\\n`):
  cclose  backend acknowledges the payload; client half-closes (FIN), waits for
          EOF from the virtual, then closes. Backend closes after its EOF.
  sclose  backend acknowledges the payload, waits 300 ms and closes (FIN);
          client waits for EOF, then closes.
  pre     control on a second virtual whose rule runs `TCP::collect 4` in
          CLIENT_ACCEPTED: client sends 2 bytes and closes before a server
          connection exists (the earlier pre-attachment close row).
"""

from __future__ import annotations

import argparse
import socket
import threading
import time

from lab import PREFIX, Run, write_conf

VIP = ("192.168.9.24", 19958)
VIP_PRE = ("192.168.9.24", 19959)
BACKEND_PORT = 19988
CASE = "STATE-8-attached-teardown"
N = PREFIX + "s8t_"

blog: list[str] = []
mode = {"m": "cclose"}


def b(msg: str) -> None:
    blog.append(f"{time.time():.3f} {msg}")


def backend_conn(s: socket.socket, peer) -> None:
    tag = f"peer={peer[0]}:{peer[1]}"
    b(f"ACCEPT {tag}")
    data = b""
    while not data.endswith(b"\n"):
        chunk = s.recv(4096)
        if not chunk:
            b(f"EOF before payload {tag} received={data!r}")
            s.close()
            return
        data += chunk
    b(f"RECV {tag} {data!r}")
    s.sendall(b"ACK " + data)
    b(f"SENT ACK {tag}")
    if mode["m"] == "sclose":
        time.sleep(0.3)
        s.shutdown(socket.SHUT_WR)
        b(f"SENT FIN (shutdown WR) {tag}")
        rest = s.recv(4096)
        b(f"RECV after FIN {tag} {rest!r} ({'EOF' if not rest else 'data'})")
        s.close()
        b(f"CLOSED {tag}")
    else:
        rest = s.recv(4096)
        b(f"RECV {tag} {rest!r} ({'EOF' if not rest else 'data'})")
        s.close()
        b(f"CLOSED (after EOF) {tag}")


def backend(stop: threading.Event) -> None:
    ls = socket.socket()
    ls.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    ls.bind(("0.0.0.0", BACKEND_PORT))
    ls.listen(8)
    ls.settimeout(0.5)
    while not stop.is_set():
        try:
            s, peer = ls.accept()
        except socket.timeout:
            continue
        threading.Thread(target=backend_conn, args=(s, peer), daemon=True).start()
    ls.close()


def client(row: str, rep: int) -> list[str]:
    log = []
    t0 = time.time()

    def c(msg):
        log.append(f"client +{(time.time() - t0) * 1000:7.1f} ms {msg}")

    if row == "pre":
        s = socket.create_connection(VIP_PRE, timeout=10)
        c(f"CONNECTED from port {s.getsockname()[1]}")
        s.sendall(b"ab")
        c("SENT b'ab'")
        time.sleep(0.5)
        s.close()
        c("CLOSED")
        return log
    s = socket.create_connection(VIP, timeout=10)
    c(f"CONNECTED from port {s.getsockname()[1]}")
    payload = f"MK{row}{rep}\n".encode()
    s.sendall(payload)
    c(f"SENT {payload!r}")
    ack = b""
    while not ack.endswith(b"\n"):
        chunk = s.recv(4096)
        if not chunk:
            break
        ack += chunk
    c(f"RECV {ack!r} (backend received the payload)")
    if row == "cclose":
        s.shutdown(socket.SHUT_WR)
        c("SENT FIN (shutdown WR)")
        rest = s.recv(4096)
        c(f"RECV {rest!r} ({'EOF' if not rest else 'data'})")
        s.close()
        c("CLOSED")
    else:
        rest = s.recv(4096)
        c(f"RECV {rest!r} ({'EOF' if not rest else 'data'})")
        s.close()
        c("CLOSED (after EOF)")
    return log


RULE = r"""ltm rule /Common/%(n)srule {
when CLIENT_ACCEPTED {
    set seq 0
    set cm [TCP::client_port]
    %(collect)s
    log local0. "FU21|S8T|cm=$cm|[incr seq]|CLIENT_ACCEPTED|t=[clock clicks -milliseconds]|tmm=[TMM::cmp_unit]"
}
when SERVER_CONNECTED {
    log local0. "FU21|S8T|cm=$cm|[incr seq]|SERVER_CONNECTED|t=[clock clicks -milliseconds]|snat_port=[TCP::local_port]"
}
when SERVER_CLOSED {
    log local0. "FU21|S8T|cm=$cm|[incr seq]|SERVER_CLOSED|t=[clock clicks -milliseconds]"
}
when CLIENT_CLOSED {
    log local0. "FU21|S8T|cm=$cm|[incr seq]|CLIENT_CLOSED|t=[clock clicks -milliseconds]"
}
}
"""


def vs(name: str, port: int, rule: str) -> str:
    return (
        f"ltm virtual /Common/{name} {{\n    destination 192.168.9.24:{port}\n    ip-protocol tcp\n"
        f"    mask 255.255.255.255\n    pool /Common/{N}pool\n    profiles {{ /Common/tcp {{ }} }}\n"
        f"    rules {{ /Common/{rule} }}\n    source 0.0.0.0/0\n"
        f"    source-address-translation {{ type automap }}\n}}\n"
    )


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--reps", type=int, default=2)
    a = ap.parse_args()
    run = Run(CASE, "STATE-8 attached TCP teardown: CLIENT_CLOSED vs SERVER_CLOSED")
    run.inventory()
    stop = threading.Event()
    threading.Thread(target=backend, args=(stop,), daemon=True).start()
    run.w(f"backend: raw TCP marker server on 192.168.9.80:{BACKEND_PORT}")
    run.section("setup")
    for kind, name, text in [
        (
            "ltm pool",
            f"{N}pool",
            f"ltm pool /Common/{N}pool {{\n    members {{ 192.168.9.80:{BACKEND_PORT} {{ address 192.168.9.80 }} }}\n}}\n",
        ),
        ("ltm rule", f"{N}rule", RULE % {"n": N, "collect": "# no collection"}),
        (
            "ltm rule",
            f"{N}pre_rule",
            RULE % {"n": N + "pre_", "collect": "TCP::collect 4"},
        ),
        ("ltm virtual", f"{N}vs", vs(f"{N}vs", VIP[1], f"{N}rule")),
        ("ltm virtual", f"{N}pre_vs", vs(f"{N}pre_vs", VIP_PRE[1], f"{N}pre_rule")),
    ]:
        ok, _ = run.merge(kind, name, write_conf(CASE, f"{name}.conf", text))
        if not ok:
            raise SystemExit(f"{name} rejected")

    for rep in range(1, a.reps + 1):
        for row in ("cclose", "sclose", "pre"):
            mode["m"] = row
            run.section(f"row {row} rep {rep} (fresh connection)")
            mark = run.log_mark()
            nb = len(blog)
            for line in client(row, rep):
                run.w(line)
            time.sleep(1.5)
            run.section(f"backend observations {row} rep {rep}")
            run.block("\n".join(blog[nb:]) or "(none)")
            run.log_since(mark, "FU21\\|S8T\\||TCL error|" + N)
    stop.set()


if __name__ == "__main__":
    main()
