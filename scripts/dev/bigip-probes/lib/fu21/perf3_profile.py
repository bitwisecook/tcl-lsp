# SPDX-License-Identifier: AGPL-3.0-or-later
"""PERF-3: iRule VM instruction profiling with `ltm rule-profiler`.

Profiler output goes to a probe-owned high-speed-log publisher whose pool is a
TCP collector on the client host, so the records never enter /var/log/ltm.
Event timing (`timing on`) is not used in any rule of this run: PERF-1/PERF-2
timing and instruction profiling are separate runs, as the runbook requires.

Bodies are the verified PERF-1 and PERF-2 bodies (results file, PERF-1 and
PERF-2 "Variants" tables) inside `when HTTP_REQUEST priority 500`, followed by
a responder rule (`when HTTP_REQUEST priority 900 { HTTP::respond 200 ... }`)
that is excluded by the profiler's rule filter.

    python3 perf3_profile.py probe            # interface and record format
    python3 perf3_profile.py run [--warm 16]  # first + 3 warm batches per variant
"""

from __future__ import annotations

import argparse
import http.client
import re
import socket
import threading
import time

from lab import PREFIX, RESULTS, Run, write_conf

VIP_PORT = 19957
HSL_PORT = 19987
CASE = "PERF-3-vm-profile"
N = PREFIX + "p3_"

DEC = "{/a%20b%2Fc%3Fd%25e}"
VARIANTS = [
    ("p1_base", ""),
    ("p1_getter", "set s [HTTP::path]"),
    ("p1_sw", 'set r [expr {[HTTP::path] starts_with "/api/"}]'),
    ("p1_mr", "set r [expr {[HTTP::path] matches_regex {^/api/}}]"),
    ("p1_rb", "set r [regexp {^/api/} [HTTP::path]]"),
    ("p1_ri", "set r [regexp -inline {^(/api/)([a-z]+)$} [HTTP::path]]"),
    ("p1_rbc", "set r [regexp {^(/api/)([a-z]+)$} [HTTP::path]]"),
    ("p2_d1", f"set r [URI::decode {DEC}]; set a [string length $r]"),
    (
        "p2_d2",
        f"set r1 [URI::decode {DEC}]; set r2 [URI::decode {DEC}]; set a [string length $r1]; set b [string length $r2]",
    ),
    (
        "p2_d1x2",
        f"set r [URI::decode {DEC}]; set a [string length $r]; set b [string length $r]",
    ),
    ("p2_cm", f'set r [class match -- "/api/v2/" equals {N}dg]'),
    ("p2_cn", f'set r [expr {{[lsearch -exact [class names {N}dg] "/api/v2/"] >= 0}}]'),
    ("p2_cm2", f'set r [class match -- "/p100/" equals {N}dg2]'),
    ("p2_cn2", f'set r [expr {{[lsearch -exact [class names {N}dg2] "/p100/"] >= 0}}]'),
]

records: list[str] = []
raw_bytes = {"n": 0, "conns": 0}
raw_stream: list[tuple[int, bytes]] = []
rec_lock = threading.Lock()


def collector(stop: threading.Event) -> None:
    """TCP high-speed-log sink. Records are split on CR, LF or NUL; the raw
    byte stream is kept as well (see `raw_stream`)."""
    ls = socket.socket()
    ls.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    ls.bind(("0.0.0.0", HSL_PORT))
    ls.listen(8)
    ls.settimeout(0.5)

    def conn(s, cid):
        buf = b""
        s.settimeout(0.5)
        while not stop.is_set():
            try:
                d = s.recv(65536)
            except TimeoutError:
                continue
            if not d:
                break
            buf += d
            parts = re.split(rb"[\r\n\x00]+", buf)
            buf = parts.pop()
            with rec_lock:
                raw_bytes["n"] += len(d)
                raw_stream.append((cid, d))
                records.extend(p.decode("utf-8", "replace") for p in parts if p)
        with rec_lock:
            if buf:
                records.append(
                    buf.decode("utf-8", "replace") + "  [unterminated at close]"
                )
        s.close()

    while not stop.is_set():
        try:
            s, _ = ls.accept()
        except TimeoutError:
            continue
        with rec_lock:
            raw_bytes["conns"] += 1
            cid = raw_bytes["conns"]
        threading.Thread(target=conn, args=(s, cid), daemon=True).start()
    ls.close()


def dg2() -> str:
    recs = "\n".join(f'        "/p{i:03d}/" {{ data v{i} }}' for i in range(200))
    return f"ltm data-group internal /Common/{N}dg2 {{\n    records {{\n{recs}\n    }}\n    type string\n}}\n"


def variant_rule(name: str, body: str) -> str:
    return f"ltm rule /Common/{N}{name} {{\nwhen HTTP_REQUEST priority 500 {{\n    {body}\n}}\n}}\n"


def get(conn: http.client.HTTPConnection, path: str) -> tuple[int, str]:
    conn.request("GET", path)
    r = conn.getresponse()
    body = r.read().decode()
    return r.status, f"{r.getheader('X-TMM')}|{body.strip()}"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=["probe", "run"])
    ap.add_argument("--warm", type=int, default=16)
    ap.add_argument("--variants", default="")
    ap.add_argument(
        "--publisher",
        default="",
        help="existing publisher to use instead of the probe-owned HSL one",
    )
    a = ap.parse_args()
    run = Run(
        CASE + ("-interface" if a.mode == "probe" else ""),
        "PERF-3 iRule VM instruction profiling",
    )
    run.inventory()
    run.section("availability on this build")
    run.tmsh(
        "tmsh list ltm rule-profiler all-properties 2>&1 | head -40; tmsh help ltm rule-profiler | sed 's/\\x1b\\[[0-9;]*m//g' | grep -A2 -E '^ +(start|stop|occ-mask|period|state)$'"
    )
    stop = threading.Event()
    threading.Thread(target=collector, args=(stop,), daemon=True).start()
    run.w(f"collector: TCP on 192.168.9.80:{HSL_PORT}, one record per line")

    variants = (
        VARIANTS
        if a.mode == "run"
        else [v for v in VARIANTS if v[0] in ("p1_base", "p1_mr")]
    )
    if a.variants:
        variants = [v for v in VARIANTS if v[0] in a.variants.split(",")]
    objs = (
        [
            (
                "ltm pool",
                f"{N}hsl_pool",
                f"ltm pool /Common/{N}hsl_pool {{\n    members {{ 192.168.9.80:{HSL_PORT} {{ address 192.168.9.80 }} }}\n}}\n",
            ),
            (
                "sys log-config destination remote-high-speed-log",
                f"{N}hsl",
                (
                    f"sys log-config destination remote-high-speed-log /Common/{N}hsl {{\n    pool-name /Common/{N}hsl_pool\n"
                    f"    protocol tcp\n}}\n"
                ),
            ),
            (
                "sys log-config publisher",
                f"{N}pub",
                f"sys log-config publisher /Common/{N}pub {{\n    destinations {{ /Common/{N}hsl {{ }} }}\n}}\n",
            ),
            (
                "ltm data-group internal",
                f"{N}dg",
                (
                    f'ltm data-group internal /Common/{N}dg {{\n    records {{\n        "/api/" {{ data base }}\n'
                    f'        "/api/v2/" {{ data specific }}\n        "/other/" {{ data other }}\n    }}\n    type string\n}}\n'
                ),
            ),
            ("ltm data-group internal", f"{N}dg2", dg2()),
            (
                "ltm rule",
                f"{N}resp",
                (
                    f"ltm rule /Common/{N}resp {{\nwhen HTTP_REQUEST priority 900 {{\n"
                    f"    HTTP::respond 200 content ok X-TMM [TMM::cmp_unit]\n}}\n}}\n"
                ),
            ),
            (
                "ltm rule",
                f"{N}trace",
                f"ltm rule /Common/{N}trace {{\nwhen HTTP_REQUEST priority 500 {{\n"
                + "".join(
                    f'    set c [catch {{{body}}} v]; log local0. "FU21|P3|check|{vn}|path=[HTTP::path]|$c/<$v>"\n'
                    for vn, body in VARIANTS
                    if body
                )
                + "}\n}\n",
            ),
        ]
        + [("ltm rule", f"{N}{vn}", variant_rule(vn, body)) for vn, body in variants]
        + [
            (
                "ltm virtual",
                f"{N}vs",
                (
                    f"ltm virtual /Common/{N}vs {{\n    destination 192.168.9.24:{VIP_PORT}\n    ip-protocol tcp\n"
                    f"    mask 255.255.255.255\n    profiles {{ /Common/tcp {{ }} /Common/http {{ }} }}\n"
                    f"    rules {{ /Common/{N}trace /Common/{N}resp }}\n    source 0.0.0.0/0\n}}\n"
                ),
            ),
        ]
    )
    run.section("setup")
    for kind, name, text in objs:
        ok, _ = run.merge(kind, name, write_conf(CASE, f"{name}.conf", text))
        if not ok:
            raise SystemExit(f"{name} rejected")

    run.section("correctness check (trace rule, no profiler, no timing)")
    mark = run.log_mark()
    c = http.client.HTTPConnection("192.168.9.24", VIP_PORT, timeout=5)
    for path in ("/api/health", "/other"):
        run.w(f"client GET {path}: {get(c, path)}")
    c.close()
    run.log_since(mark, "FU21\\|P3\\||TCL error")

    prof = f"{N}prof"
    pconf = write_conf(
        CASE,
        f"{prof}.conf",
        f"ltm rule-profiler /Common/{prof} {{\n    event-filter {{ HTTP_REQUEST }}\n"
        f"    occ-mask {{ event rule rule-vm cmd-vm cmd var-mod bytecode }}\n"
        f"    period 600000\n    publisher {a.publisher or f'/Common/{N}pub'}\n    rule-filter {{ /Common/{N}p1_base }}\n"
        f"    state disabled\n    vs-filter {{ /Common/{N}vs }}\n}}\n",
    )
    ok, _ = run.merge("ltm rule-profiler", prof, pconf)
    if not ok:
        raise SystemExit("rule-profiler rejected")
    run.tmsh(f"tmsh list ltm rule-profiler {prof} all-properties")

    for vn, _body in variants:
        run.section(f"variant {vn}")
        run.modify(
            f"tmsh modify ltm virtual {N}vs rules {{ /Common/{N}{vn} /Common/{N}resp }}"
        )
        run.modify(
            f"tmsh modify ltm rule-profiler {prof} rule-filter replace-all-with {{ /Common/{N}{vn} }} "
            f"period 600000 state enabled"
        )
        rc, _ = run.modify(f"tmsh start ltm rule-profiler {prof}")
        if rc != 0:
            run.modify(f"tmsh modify ltm rule-profiler {prof} start")
        time.sleep(1.0)
        batches = [("first", 1)] + [(f"warm{i}", a.warm) for i in (1, 2, 3)]
        if a.mode == "probe":
            batches = [("first", 1), ("warm1", 2)]
        with rec_lock:
            nb = len(records)
            nr = len(raw_stream)
        vmark = run.log_mark()
        plan = []
        for bname, n in batches:
            c = http.client.HTTPConnection("192.168.9.24", VIP_PORT, timeout=5)
            c.connect()
            cport = c.sock.getsockname()[1]
            tmms, statuses = set(), set()
            for _ in range(n):
                st, info = get(c, "/api/health")
                tmms.add(info.split("|")[0])
                statuses.add(st)
                time.sleep(0.02)
            c.close()
            plan.append((bname, n, cport, sorted(tmms), sorted(statuses)))
            time.sleep(0.5)
        # The HSL publisher delivered this profiler's records only after `stop`
        # (interface runs 20261208T1028/1030), so stop first, then collect.
        rc, _ = run.modify(f"tmsh stop ltm rule-profiler {prof}")
        if rc != 0:
            run.modify(f"tmsh modify ltm rule-profiler {prof} stop")
        run.modify(f"tmsh modify ltm rule-profiler {prof} state disabled")
        time.sleep(8.0)
        with rec_lock:
            got = records[nb:]
            raw = raw_stream[nr:]
        rawpath = RESULTS / f"{run.path.stem}.{vn}.hsl.raw"
        rawpath.write_bytes(b"".join(d for _cid, d in raw))
        run.w(
            f"variant {vn}: {len(got)} profiler records, {sum(len(d) for _c, d in raw)} raw HSL bytes "
            f"in {len(raw)} chunks -> {rawpath.name}"
        )
        if a.publisher:
            run.log_since(
                vmark,
                "RP_|iRule profiler|" + N,
                label="appliance /var/log/ltm (publisher " + a.publisher + ")",
            )
        for bname, n, cport, tmms, statuses in plan:
            mine = [r for r in got if f",192.168.9.80,{cport}," in r]
            path = RESULTS / f"{run.path.stem}.{vn}.{bname}.records.txt"
            path.write_text("\n".join(mine) + ("\n" if mine else ""), encoding="utf-8")
            run.w(
                f"batch {vn} {bname}: {n} requests on one keep-alive connection from client port {cport}, "
                f"TMM {tmms}, status {statuses}, {len(mine)} profiler records -> {path.name}"
            )
            run.block("\n".join(mine[:30]) + ("\n..." if len(mine) > 30 else ""))
        other = [r for r in got if not any(f",192.168.9.80,{p[2]}," in r for p in plan)]
        run.w(f"records not attributable to a batch client port: {len(other)}")
        run.block("\n".join(other[:20]))
    run.modify(f"tmsh modify ltm virtual {N}vs rules none")
    stop.set()


if __name__ == "__main__":
    main()
