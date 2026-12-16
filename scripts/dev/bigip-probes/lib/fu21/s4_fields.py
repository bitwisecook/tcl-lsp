# SPDX-License-Identifier: AGPL-3.0-or-later
"""STATE-4 follow-up: `LB::server` field getters around `LB::reselect`.

TCP/HTTP/1.1 virtual, SNAT automap. HTTP_REQUEST explicitly selects a dead
member; LB_FAILED reads the getters, runs one `LB::reselect` (guard set first),
and reads them again; every LB_SELECTED reads them too.

Pools (monitor none):
  PA  two ports on one address: 192.168.9.80:19985 (nothing listening -> RST)
      and 192.168.9.80:19984 (echo backend)
  PB  two addresses, one port: 192.168.9.251:19984 (no host answers ARP)
      and 192.168.9.80:19984
  PC  second pool, live member 192.168.9.80:19984

Rows (x-lab-mode header, fresh client connection each):
  ports       PA dead port   -> LB::reselect pool PA member .80 19984
  ports_none  PA dead port   -> no action (control)
  addrs       PB dead addr   -> LB::reselect pool PB member .80 19984
  addrs_none  PB dead addr   -> no action (control)
  xpool       PA dead port   -> LB::reselect pool PC member .80 19984
"""

from __future__ import annotations

import argparse
import http.server
import subprocess
import threading
import time

from lab import PREFIX, Run, write_conf

VIP_PORT = 19954
LIVE = 19984
DEAD_PORT = 19985
DEAD_ADDR = "192.168.9.251"
TAG = "S4F"
CASE = "STATE-4-field-getters"
N = PREFIX + "s4f_"

backend_log: list[str] = []


class Echo(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        body = f"echo {self.path} marker={self.headers.get('X-Lab-Marker')}\n".encode()
        backend_log.append(
            f"{time.time():.3f} REQUEST from {self.client_address[0]}:{self.client_address[1]} "
            f"{self.path} marker={self.headers.get('X-Lab-Marker')}"
        )
        self.send_response(200)
        self.send_header("X-Lab-Conn", f"p{LIVE}:{self.client_address[1]}")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


def getters(where: str) -> str:
    parts = []
    for key, cmd in (
        ("server", "LB::server"),
        ("pool", "LB::server pool"),
        ("addr", "LB::server addr"),
        ("port", "LB::server port"),
    ):
        parts.append(f"{key}=[set c [catch {{{cmd}}} v]]/<$v>")
    return f'log local0. "FU21|S4F|$mk|[incr seq]|{where}|' + "|".join(parts) + '"'


def rule() -> str:
    pa, pb, pc = f"/Common/{N}pa", f"/Common/{N}pb", f"/Common/{N}pc"
    return f"""ltm rule /Common/{N}rule {{
when CLIENT_ACCEPTED {{
    set seq 0
    set guard 0
    set mk "-"
}}
when HTTP_REQUEST {{
    set mode [HTTP::header value X-Lab-Mode]
    set mk "[HTTP::header value X-Lab-Marker]/$mode"
    switch -- $mode {{
        ports - ports_none - xpool {{ pool {pa} member 192.168.9.80 {DEAD_PORT} }}
        addrs - addrs_none {{ pool {pb} member {DEAD_ADDR} {LIVE} }}
    }}
    log local0. "FU21|S4F|$mk|[incr seq]|HTTP_REQUEST|cport=[TCP::client_port]|tmm=[TMM::cmp_unit]"
}}
when LB_SELECTED {{
    {getters("LB_SELECTED")}
}}
when LB_FAILED {{
    {getters("LB_FAILED before")}
    if {{$guard == 0}} {{
        switch -- $mode {{
            ports {{ set guard 1; set rc [catch {{LB::reselect pool {pa} member 192.168.9.80 {LIVE}}} r] }}
            addrs {{ set guard 1; set rc [catch {{LB::reselect pool {pb} member 192.168.9.80 {LIVE}}} r] }}
            xpool {{ set guard 1; set rc [catch {{LB::reselect pool {pc} member 192.168.9.80 {LIVE}}} r] }}
            default {{ set rc none; set r none }}
        }}
        log local0. "FU21|S4F|$mk|[incr seq]|LB_FAILED reselect|guard=$guard|rc=$rc|r=<$r>"
        {getters("LB_FAILED after")}
    }}
}}
when SERVER_CONNECTED {{
    log local0. "FU21|S4F|$mk|[incr seq]|SERVER_CONNECTED|server=[IP::server_addr]:[TCP::server_port]"
}}
when HTTP_RESPONSE {{
    log local0. "FU21|S4F|$mk|[incr seq]|HTTP_RESPONSE|status=[HTTP::status]|conn=[HTTP::header value X-Lab-Conn]"
    {getters("HTTP_RESPONSE")}
}}
when CLIENT_CLOSED {{
    log local0. "FU21|S4F|$mk|[incr seq]|CLIENT_CLOSED"
}}
}}
"""


def pool(name: str, members: list[tuple[str, int]]) -> str:
    m = "\n".join(f"        {a}:{p} {{ address {a} }}" for a, p in members)
    return f"ltm pool /Common/{name} {{\n    members {{\n{m}\n    }}\n}}\n"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--reps", type=int, default=2)
    a = ap.parse_args()
    run = Run(CASE, "STATE-4 selected-member field getters around LB::reselect")
    run.inventory()
    srv = http.server.ThreadingHTTPServer(("0.0.0.0", LIVE), Echo)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    run.w(
        f"backend: HTTP/1.1 echo on 192.168.9.80:{LIVE}; nothing listens on 192.168.9.80:{DEAD_PORT}; "
        f"{DEAD_ADDR} did not answer ping or ARP from the client host before the run"
    )

    objs = [
        (
            "ltm pool",
            f"{N}pa",
            pool(f"{N}pa", [("192.168.9.80", DEAD_PORT), ("192.168.9.80", LIVE)]),
        ),
        (
            "ltm pool",
            f"{N}pb",
            pool(f"{N}pb", [(DEAD_ADDR, LIVE), ("192.168.9.80", LIVE)]),
        ),
        ("ltm pool", f"{N}pc", pool(f"{N}pc", [("192.168.9.80", LIVE)])),
        ("ltm rule", f"{N}rule", rule()),
        (
            "ltm virtual",
            f"{N}vs",
            (
                f"ltm virtual /Common/{N}vs {{\n    destination 192.168.9.24:{VIP_PORT}\n    ip-protocol tcp\n"
                f"    mask 255.255.255.255\n    pool /Common/{N}pa\n    profiles {{ /Common/tcp {{ }} /Common/http {{ }} }}\n"
                f"    rules {{ /Common/{N}rule }}\n    source 0.0.0.0/0\n"
                f"    source-address-translation {{ type automap }}\n}}\n"
            ),
        ),
    ]
    run.section("setup")
    for kind, name, text in objs:
        ok, _ = run.merge(kind, name, write_conf(CASE, f"{name}.conf", text))
        if not ok:
            raise SystemExit(f"{name} rejected")
    run.tmsh(f"tmsh list ltm virtual {N}vs; tmsh list ltm pool {N}pa {N}pb {N}pc")

    for rep in range(1, a.reps + 1):
        for mode in ("ports", "ports_none", "addrs", "addrs_none", "xpool"):
            run.section(f"row {mode} rep {rep}")
            mark = run.log_mark()
            nb = len(backend_log)
            t0 = time.time()
            p = subprocess.run(
                [
                    "curl",
                    "-sS",
                    "-m",
                    "40",
                    "-o",
                    "-",
                    "-w",
                    "\\ncurl: http_code=%{http_code} time_total=%{time_total}\\n",
                    "-H",
                    f"X-Lab-Marker: {mode}{rep}",
                    "-H",
                    f"X-Lab-Mode: {mode}",
                    f"http://192.168.9.24:{VIP_PORT}/s4f/{mode}",
                ],
                check=False,
                capture_output=True,
                text=True,
            )
            run.w(f"client: curl rc={p.returncode} after {time.time() - t0:.3f}s")
            run.block(p.stdout + p.stderr)
            time.sleep(0.5)
            run.section(f"backend observations {mode} rep {rep}")
            run.block("\n".join(backend_log[nb:]) or "(none)")
            run.log_since(
                mark, f"FU21\\|S4F\\||TCL error|RST sent.*192.168.9.24:{VIP_PORT}|{N}"
            )
    srv.shutdown()


if __name__ == "__main__":
    main()
