# SPDX-License-Identifier: AGPL-3.0-or-later
"""STATE-3 follow-up: client and backend HTTP/2 stream identities.

Stack: client HTTP/2 over TLS (ALPN h2) -> BIG-IP virtual with client-side
http2, http, httprouter and server-side http2 (activation always) -> h2c
prior-knowledge echo backend on the client host. The backend echoes its own
stream ID and a connection marker. The rule answers `/local*` locally.

Rows (each on a fresh client connection):
  L  stream 1 `/local` (local response, no backend request), then stream 3 `/fwd`
  F  first-stream forwarding control: stream 1 `/fwd`, then stream 3 `/fwd`

Needs the `h2` package (python3 -m venv; pip install h2).
"""

from __future__ import annotations

import argparse
import socket
import ssl
import threading
import time

import h2.config
import h2.connection
import h2.events
from lab import PREFIX, Run, write_conf

VIP = ("192.168.9.24", 19953)
BACKEND_PORT = 19983
TAG = "S3ID"
CASE = "STATE-3-stream-ids"
N = PREFIX + "s3id_"

backend_log: list[str] = []
blog_lock = threading.Lock()


def blog(msg: str) -> None:
    with blog_lock:
        backend_log.append(f"{time.time():.3f} {msg}")


def backend_conn(sock: socket.socket, cid: int, peer) -> None:
    conn = h2.connection.H2Connection(
        h2.config.H2Configuration(client_side=False, header_encoding="utf-8")
    )
    conn.initiate_connection()
    sock.sendall(conn.data_to_send())
    marker = f"h2c{cid}:{peer[1]}"
    blog(f"ACCEPT conn={marker}")
    reqs: dict[int, dict] = {}
    try:
        while True:
            data = sock.recv(65535)
            if not data:
                blog(f"EOF conn={marker}")
                break
            for ev in conn.receive_data(data):
                if isinstance(ev, h2.events.RequestReceived):
                    hdrs = dict(ev.headers)
                    reqs[ev.stream_id] = hdrs
                    blog(
                        f"REQUEST conn={marker} server_stream={ev.stream_id} path={hdrs.get(':path')} "
                        f"marker={hdrs.get('x-lab-marker')}"
                    )
                if isinstance(ev, h2.events.StreamEnded) and ev.stream_id in reqs:
                    hdrs = reqs.pop(ev.stream_id)
                    body = f"backend stream {ev.stream_id} conn {marker}\n".encode()
                    conn.send_headers(
                        ev.stream_id,
                        [
                            (":status", "200"),
                            ("x-lab-backend-stream", str(ev.stream_id)),
                            ("x-lab-backend-conn", marker),
                            ("x-lab-backend-marker", hdrs.get("x-lab-marker", "")),
                            ("content-length", str(len(body))),
                        ],
                    )
                    conn.send_data(ev.stream_id, body, end_stream=True)
                    blog(f"RESPONSE conn={marker} server_stream={ev.stream_id}")
            out = conn.data_to_send()
            if out:
                sock.sendall(out)
    except OSError as e:
        blog(f"ERROR conn={marker} {e}")
    finally:
        sock.close()


def backend_serve(stop: threading.Event) -> None:
    ls = socket.socket()
    ls.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    ls.bind(("0.0.0.0", BACKEND_PORT))
    ls.listen(16)
    ls.settimeout(0.5)
    cid = 0
    while not stop.is_set():
        try:
            s, peer = ls.accept()
        except TimeoutError:
            continue
        cid += 1
        threading.Thread(target=backend_conn, args=(s, cid, peer), daemon=True).start()
    ls.close()


def client_row(row: str, rep: int) -> list[str]:
    log = []
    ctx = ssl.create_default_context()
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE
    ctx.set_alpn_protocols(["h2"])
    raw = socket.create_connection(VIP, timeout=10)
    cport = raw.getsockname()[1]
    s = ctx.wrap_socket(raw, server_hostname="api.example.test")
    log.append(f"client: TCP from port {cport}, ALPN={s.selected_alpn_protocol()}")
    conn = h2.connection.H2Connection(
        h2.config.H2Configuration(client_side=True, header_encoding="utf-8")
    )
    conn.initiate_connection()
    s.sendall(conn.data_to_send())
    paths = ["/local", "/fwd"] if row == "L" else ["/fwd", "/fwd"]
    for i, path in enumerate(paths):
        sid = conn.get_next_available_stream_id()
        mk = f"{row}{rep}{'ab'[i]}"
        conn.send_headers(
            sid,
            [
                (":method", "GET"),
                (":scheme", "https"),
                (":authority", "api.example.test"),
                (":path", path),
                ("x-lab-marker", mk),
            ],
            end_stream=True,
        )
        s.sendall(conn.data_to_send())
        log.append(f"client: sent stream {sid} {path} marker={mk}")
        done = False
        while not done:
            data = s.recv(65535)
            if not data:
                log.append("client: EOF")
                return log
            for ev in conn.receive_data(data):
                if isinstance(ev, h2.events.ResponseReceived):
                    h = dict(ev.headers)
                    log.append(
                        f"client: response stream {ev.stream_id} headers "
                        + " ".join(f"{k}={v}" for k, v in sorted(h.items()))
                    )
                if isinstance(ev, h2.events.DataReceived):
                    conn.acknowledge_received_data(
                        ev.flow_controlled_length, ev.stream_id
                    )
                    log.append(f"client: body stream {ev.stream_id} {ev.data!r}")
                if isinstance(ev, h2.events.StreamEnded) and ev.stream_id == sid:
                    done = True
            out = conn.data_to_send()
            if out:
                s.sendall(out)
    conn.close_connection()
    s.sendall(conn.data_to_send())
    s.close()
    return log


RULE = r"""ltm rule /Common/%(n)srule {
when CLIENT_ACCEPTED {
    set cport [TCP::client_port]
    log local0. "FU21|S3ID|CLIENT_ACCEPTED|t=[clock clicks -milliseconds]|tmm=[TMM::cmp_unit]|cport=$cport"
}
when HTTP_REQUEST {
    set mk [HTTP::header value x-lab-marker]
    set sc [catch {HTTP2::stream} sid]
    log local0. "FU21|S3ID|HTTP_REQUEST|t=[clock clicks -milliseconds]|mk=$mk|path=[HTTP::path]|HTTP2::stream=$sc/<$sid>|version=[HTTP::version]"
    if {[HTTP::path] starts_with "/local"} {
        set rc [catch {HTTP::respond 200 content "local $mk\n" X-Lab-Local-Stream $sid} r]
        log local0. "FU21|S3ID|RESPOND|t=[clock clicks -milliseconds]|mk=$mk|rc=$rc|r=<$r>"
        return
    }
}
when HTTP_RESPONSE {
    set sc [catch {HTTP2::stream} sid]
    set mke [info exists mk]
    log local0. "FU21|S3ID|HTTP_RESPONSE|t=[clock clicks -milliseconds]|mk_exists=$mke|mk=[expr {$mke ? $mk : "-"}]|HTTP2::stream=$sc/<$sid>|backend_stream=<[HTTP::header value x-lab-backend-stream]>|backend_conn=<[HTTP::header value x-lab-backend-conn]>|backend_marker=<[HTTP::header value x-lab-backend-marker]>"
}
}
"""


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--reps", type=int, default=3)
    a = ap.parse_args()
    run = Run(CASE, "STATE-3 distinct client and backend HTTP/2 stream IDs")
    run.inventory()
    stop = threading.Event()
    threading.Thread(target=backend_serve, args=(stop,), daemon=True).start()
    run.w(f"backend: h2c prior-knowledge echo listening on 192.168.9.80:{BACKEND_PORT}")

    objs = [
        (
            "ltm profile client-ssl",
            f"{N}cssl",
            f"ltm profile client-ssl /Common/{N}cssl {{\n    defaults-from /Common/clientssl\n    renegotiation disabled\n}}\n",
        ),
        (
            "ltm profile http2",
            f"{N}h2c",
            f"ltm profile http2 /Common/{N}h2c {{\n    defaults-from /Common/http2\n}}\n",
        ),
        (
            "ltm profile http2",
            f"{N}h2s",
            f"ltm profile http2 /Common/{N}h2s {{\n    defaults-from /Common/http2\n    activation-modes {{ always }}\n}}\n",
        ),
        (
            "ltm pool",
            f"{N}pool",
            f"ltm pool /Common/{N}pool {{\n    members {{ 192.168.9.80:{BACKEND_PORT} {{ address 192.168.9.80 }} }}\n}}\n",
        ),
        ("ltm rule", f"{N}rule", RULE % {"n": N}),
        (
            "ltm virtual",
            f"{N}vs",
            (
                f"ltm virtual /Common/{N}vs {{\n    destination 192.168.9.24:{VIP[1]}\n    ip-protocol tcp\n"
                f"    mask 255.255.255.255\n    pool /Common/{N}pool\n    profiles {{\n        /Common/tcp {{ }}\n"
                f"        /Common/{N}cssl {{ context clientside }}\n        /Common/http {{ }}\n"
                f"        /Common/{N}h2c {{ context clientside }}\n        /Common/{N}h2s {{ context serverside }}\n"
                f"        /Common/httprouter {{ }}\n    }}\n    rules {{ /Common/{N}rule }}\n"
                f"    source 0.0.0.0/0\n    source-address-translation {{ type automap }}\n}}\n"
            ),
        ),
    ]
    run.section("setup")
    for kind, name, text in objs:
        ok, _ = run.merge(kind, name, write_conf(CASE, f"{name}.conf", text))
        if not ok:
            raise SystemExit(f"{name} rejected")
    run.tmsh(f"tmsh list ltm virtual {N}vs")

    for rep in range(1, a.reps + 1):
        for row in ("L", "F"):
            run.section(f"row {row} rep {rep} (fresh client connection)")
            mark = run.log_mark()
            nb = len(backend_log)
            for line in client_row(row, rep):
                run.w(line)
            time.sleep(0.5)
            run.section(f"backend observations row {row} rep {rep}")
            run.block("\n".join(backend_log[nb:]) or "(none)")
            run.log_since(mark, "FU21\\|S3ID\\||TCL error|" + N)
    stop.set()


if __name__ == "__main__":
    main()
