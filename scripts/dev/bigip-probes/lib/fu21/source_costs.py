# SPDX-License-Identifier: AGPL-3.0-or-later
"""SRC-1: source costs, branch percentages and request latency evidence.

The editor identity is a disposable `resource-admin` user over iControl REST
(rule readback, timing stats, profiler lifecycle, /var/log/ltm reads). Root
over ssh/tmsh sets up, captures resident bytecode as a lab control, and tears
down. This host is the client and the origin, so client-leg and server-leg
packets are captured on one clock (sudo tcpdump on eth0).

  S1  deployed revision    rule source and digest over REST at start and end
  S2  instruction map      resident TMM bytecode for that revision, decoded to
                           PC-addressed instructions and command source ranges
  S3  branch targets       780 `/api/` and 220 fallback requests profiled with
                           `bytecode` occurrences in batches; each request's
                           mnemonic stream is replayed through the decoded code
                           to recover branch edges, compared with the client
                           and origin tallies
  S4  cost counters        `timing on` cycles for loop sizes 0..1000 against the
                           in-rule `clock clicks` microsecond delta
  S5  cross-leg latency    in-rule `clock clicks` event times on both legs, read
                           over REST, against client/origin packets and the
                           origin's own receive/send times
"""

from __future__ import annotations

import hashlib
import http.client
import http.server
import json
import random
import re
import socket
import statistics
import subprocess
import threading
import time
from collections import Counter, defaultdict
from pathlib import Path

import rest_api_roles as rr
from lab import PREFIX, RESULTS, Run, ssh, write_conf

CASE = "SRC-1-costs"
N = PREFIX + "s1_"
HOST, BIG = "192.168.9.80", "192.168.9.24"
VIP_B, VIP_C, VIP_L = 19963, 19964, 19965
ORIGIN, HSL_P = 19992, 19982
MHZ = 3878.4  # /proc/cpuinfo on the VE, recorded in the transcript
HERE = Path(__file__).resolve().parent
OPCODES = RESULTS / "tmm-bytecode" / "tmm-opcodes.json"
RP = "/mgmt/tm/ltm/rule-profiler"

BRANCH_BODY = """when HTTP_REQUEST {
    set fu21_src1_marker branch
    set p [HTTP::path]
    if {[string match "/api/*" $p]} {
        set n [string length $p]
    } else {
        set n [string length $p]
    }
    for {set i 0} {$i < 3} {incr i} {
        set m $i
    }
}"""

COST_BODY = """timing on
when HTTP_REQUEST {
    set t0 [clock clicks]
    set n [lindex [split [HTTP::path] "/"] 2]
    for {set i 0} {$i < $n} {incr i} {
        set x [string length "fu21-src1-cost"]
    }
    set dt [expr {[clock clicks] - $t0}]
    log local0. "FU21SRC|cost|$n|$dt"
}"""

EVENTS = [
    ("CLIENT_ACCEPTED", "c"),
    ("HTTP_REQUEST", "c"),
    ("LB_SELECTED", "c"),
    ("SERVER_CONNECTED", "s"),
    ("HTTP_REQUEST_SEND", "s"),
    ("HTTP_RESPONSE", "s"),
    ("HTTP_RESPONSE_RELEASE", "c"),
    ("SERVER_CLOSED", "s"),
    ("CLIENT_CLOSED", "c"),
]


def lat_body() -> str:
    out = []
    for ev, side in EVENTS:
        tup = (
            "[IP::client_addr]:[TCP::client_port]"
            if side == "c"
            else "[IP::local_addr]:[TCP::local_port]-[IP::server_addr]:[TCP::server_port]"
        )
        rid = "set rid [HTTP::header X-Req-Id]\n    " if ev == "HTTP_REQUEST" else ""
        pre = (
            "if {![info exists rid]} { set rid - }\n    "
            if ev not in ("HTTP_REQUEST",)
            else ""
        )
        out.append(
            f"when {ev} {{\n    set t [clock clicks]\n    {rid}{pre}"
            f'log local0. "FU21SRC|lat|$t|{ev}|$rid|[TMM::cmp_unit]|{tup}"\n}}'
        )
    return "\n".join(out)


# origin ---------------------------------------------------------------------------
TALLY: Counter = Counter()
ORIGIN_LOG: list[tuple[str, float, float]] = []


class Origin(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        t_recv = time.time()
        seg = self.path.split("/")
        TALLY[seg[1] if len(seg) > 1 else ""] += 1
        if seg[1] == "lat":
            time.sleep(int(seg[2]) / 1000)
        body = b"origin\n"
        t_send = time.time()
        ORIGIN_LOG.append((self.headers.get("X-Req-Id", "-"), t_recv, t_send))
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_a):
        pass

    def handle(self):
        try:
            super().handle()
        except ConnectionResetError:
            pass


# HSL collector for profiler records --------------------------------------------------
class Sink:
    def __init__(self, port):
        self.recs: list[str] = []
        self.lock = threading.Lock()
        self.stop = threading.Event()
        ls = socket.socket()
        ls.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        ls.bind(("0.0.0.0", port))
        ls.listen(8)
        ls.settimeout(0.5)
        self.ls = ls
        threading.Thread(target=self._serve, daemon=True).start()

    def _serve(self):
        while not self.stop.is_set():
            try:
                s, _ = self.ls.accept()
            except TimeoutError:
                continue
            threading.Thread(target=self._conn, args=(s,), daemon=True).start()

    def _conn(self, s):
        buf = b""
        s.settimeout(0.5)
        while not self.stop.is_set():
            try:
                d = s.recv(65536)
            except TimeoutError:
                continue
            if not d:
                break
            buf += d
            parts = re.split(rb"[\r\n\x00]+", buf)
            buf = parts.pop()
            with self.lock:
                self.recs.extend(p.decode("utf-8", "replace") for p in parts if p)

    def since(self, m):
        with self.lock:
            return self.recs[m:]

    def mark(self):
        with self.lock:
            return len(self.recs)


# bytecode decode and replay -------------------------------------------------------------
def load_spec() -> dict[int, dict]:
    return {
        row["opcode"]: row for row in json.loads(OPCODES.read_text())["instructions"]
    }


def decode(code: bytes, spec) -> dict[int, tuple[str, int, int | None]]:
    """PC -> (mnemonic, size, jump target or None)."""
    out, pc = {}, 0
    while pc < len(code):
        inst = spec[code[pc]]
        m, size = inst["mnemonic"], inst["size"]
        tgt = (
            pc + int.from_bytes(code[pc + 1 : pc + size], "big", signed=True)
            if m.startswith("jump")
            else None
        )
        out[pc] = (m, size, tgt)
        pc += size
    return out


def cmd_ranges(rec) -> list[tuple[int, int, int, int]]:
    import validate_tmm_irule_goldens as v

    return list(v.command_map(rec))


CMP_FUSE = {"eq", "neq", "lt", "gt", "le", "ge", "streq", "strneq"}
STORE_FUSE = ("store", "incr")


def replay(ins, seq: list[str]):
    """Follow one request's mnemonic stream through the decoded code.

    Returns (status, edges) where edges is a list of (branch pc, 'taken'|'fall').
    status: exact (one path), ambiguous (several paths with different edges),
    or unmatched."""
    states = [(0, ())]
    for m in seq:
        nxt = []
        for pc, edges in states:
            if pc not in ins or ins[pc][0] != m:
                continue
            mn, size, tgt = ins[pc]
            after = pc + size
            if mn.startswith(("jumpTrue", "jumpFalse")):
                nxt.append((tgt, edges + ((pc, "taken"),)))
                nxt.append((after, edges + ((pc, "fall"),)))
            elif mn.startswith("jump"):
                nxt.append((tgt, edges))
            elif mn == "done":
                nxt.append((-1, edges))
            elif (
                mn in CMP_FUSE
                and after in ins
                and ins[after][0].startswith(("jumpTrue", "jumpFalse"))
            ):
                # Tcl 8.4 peephole: a comparison executes its following
                # conditional jump without dispatching (no record) it.
                j = ins[after]
                nxt.append((j[2], edges + ((after, "taken"),)))
                nxt.append((after + j[1], edges + ((after, "fall"),)))
            elif mn.startswith(STORE_FUSE) and after in ins and ins[after][0] == "pop":
                # Tcl 8.4 peephole: a store or incr skips a following pop.
                nxt.append((after + ins[after][1], edges))
            else:
                nxt.append((after, edges))
        states = nxt
        if not states:
            return "unmatched", []
    done = {e for pc, e in states if pc == -1}
    if len(done) == 1:
        return "exact", list(next(iter(done)))
    return ("ambiguous" if done else "unmatched"), []


# helpers ----------------------------------------------------------------------------------------
def get_one(port: int, path: str, headers=None, conn=None):
    c = conn or http.client.HTTPConnection(BIG, port, timeout=10)
    if c.sock is None:
        c.connect()
    lp = c.sock.getsockname()[1]
    c.request("GET", path, headers=headers or ({} if conn else {"Connection": "close"}))
    r = c.getresponse()
    r.read()
    if not conn:
        c.close()
    return r.status, lp


def rule_snapshot(r: rr.Rest, name: str, label: str) -> tuple[str, int]:
    _st, p = r.call(
        "GET",
        f"/mgmt/tm/ltm/rule/~Common~{name}",
        show=2500,
        note=f"deployed revision ({label})",
    )
    src = p.get("apiAnonymous", "") if isinstance(p, dict) else ""
    d = hashlib.sha256(src.encode()).hexdigest()
    r.run.w(
        f"revision {label}: generation {p.get('generation') if isinstance(p, dict) else '?'}; "
        f"sha256(apiAnonymous) {d}"
    )
    return d, p.get("generation", 0) if isinstance(p, dict) else 0


def rest_log(r: rr.Rest, since: str, tag: str) -> list[str]:
    _st, p = r.call(
        "GET",
        f"/mgmt/tm/sys/log/ltm/stats?options=range,{since}",
        show=0,
        note=f"read {tag} lines",
    )
    return [line for line in rr.log_lines(p) if tag in line]


# S1/S2 --------------------------------------------------------------------------------------------
def capture_bytecode(run: Run, name: str) -> list[dict]:
    run.section(
        "S2: resident bytecode capture for the deployed revision (lab control, root)"
    )
    subprocess.run(
        [
            "scp",
            "-q",
            "-o",
            "LogLevel=ERROR",
            str(HERE / "capture_tmm_irule_bytecode.py"),
            "bigip:/var/tmp/fu21_capture.py",
        ],
        check=True,
    )
    _rc, out = ssh(
        f"tmsh -q -c 'cd /; list ltm rule /Common/{name}' > /var/tmp/fu21_src1.scf; "
        f"python3 /var/tmp/fu21_capture.py $(pidof tmm.0 || pgrep -o -x tmm.0) < /var/tmp/fu21_src1.scf "
        f"> /var/tmp/fu21_src1.jsonl 2>/var/tmp/fu21_src1.err; echo rc=$?; cat /var/tmp/fu21_src1.err",
        timeout=600,
    )
    run.block(out)
    _, scf = ssh("cat /var/tmp/fu21_src1.scf")
    _, jl = ssh(
        "cat /var/tmp/fu21_src1.jsonl; rm -f /var/tmp/fu21_src1.* /var/tmp/fu21_capture.py"
    )
    base = run.path.with_name(run.path.stem)
    Path(f"{base}.branch-rule.scf").write_text(scf, encoding="utf-8")
    Path(f"{base}.branch-rule.jsonl").write_text(jl, encoding="utf-8")
    p = subprocess.run(
        [
            "python3",
            "-I",
            str(HERE / "validate_tmm_irule_goldens.py"),
            str(OPCODES),
            f"{base}.branch-rule.scf",
            f"{base}.branch-rule.jsonl",
        ],
        check=False,
        capture_output=True,
        text=True,
    )
    run.w(
        "$ validate_tmm_irule_goldens.py tmm-opcodes.json branch-rule.scf branch-rule.jsonl"
    )
    run.block(p.stdout + p.stderr)
    run.w(f"  [rc={p.returncode}]")
    return [json.loads(line) for line in jl.splitlines() if line.strip()]


def listing(run: Run, rec: dict, spec) -> dict:
    code = bytes.fromhex(rec["code_hex"])
    src = bytes.fromhex(rec["source_hex"]).decode()
    ins = decode(code, spec)
    cm = cmd_ranges(rec)
    lines = []
    for pc, (m, size, tgt) in ins.items():
        owners = [(c0, cl, s0, sl) for c0, cl, s0, sl in cm if c0 <= pc < c0 + cl]
        inner = min(owners, key=lambda o: o[1]) if owners else None
        line = src[: inner[2]].count("\n") + 1 if inner else None
        text = src[inner[2] : inner[2] + inner[3]].split("\n")[0][:48] if inner else ""
        lines.append(
            f"{pc:4d}  {code[pc : pc + size].hex(' '):<15} {m:<16} {'-> ' + str(tgt) if tgt is not None else '':<8}"
            f" body line {line}: {text}"
        )
    run.section(
        f"decoded instruction map (source {len(src)} bytes, {len(code)} code bytes, {len(cm)} commands)"
    )
    run.block("\n".join(lines))
    return ins


# S3 ----------------------------------------------------------------------------------------------
def branch_run(
    run: Run, r: rr.Rest, sink: Sink, ins, src: str, batches: int = 50, size: int = 20
) -> None:
    run.section(
        f"S3: branch fixture -- 780 /api/ and 220 fallback requests, {batches} profiled batches of {size}"
    )
    rng = random.Random(20261209)
    seq = ["api"] * 780 + ["other"] * 220
    rng.shuffle(seq)
    name = f"{N}rp"
    run.require_absent("ltm rule-profiler", name)
    run.owned.append(("ltm rule-profiler", name))
    r.call(
        "POST",
        RP,
        {
            "name": name,
            "partition": "Common",
            "vsFilter": [f"/Common/{N}vs_b"],
            "ruleFilter": [f"/Common/{N}branch"],
            "eventFilter": ["HTTP_REQUEST"],
            "occMask": ["event", "rule-vm", "bytecode"],
            "period": 600000,
            "publisher": f"/Common/{N}pub",
            "state": "enabled",
        },
        note="create",
    )
    client = Counter()
    per_req: dict[int, str] = {}
    streams: dict[int, list[str]] = {}
    status = Counter()
    edges = Counter()
    trunc = 0
    raw_all = []
    for b in range(batches):
        chunk = seq[b * size : (b + 1) * size]
        m = sink.mark()
        r.call(
            "POST",
            RP,
            {"command": "start", "name": f"/Common/{name}"},
            show=0,
            note=f"start batch {b}",
        )
        ports = {}
        for i, kind in enumerate(chunk):
            st, lp = get_one(VIP_B, f"/{kind}/{b}-{i}")
            client[(kind, st)] += 1
            ports[lp] = kind
        r.call(
            "POST",
            RP,
            {"command": "stop", "name": f"/Common/{name}"},
            show=0,
            note=f"stop batch {b}",
        )
        deadline = time.time() + 15
        while time.time() < deadline:
            recs = sink.since(m)
            exits = {int(x.split(",")[7]) for x in recs if ",RP_EVENT_EXIT," in x}
            if set(ports) <= exits or any("exceed" in x for x in recs):
                break
            time.sleep(0.5)
        time.sleep(0.5)
        recs = sink.since(m)
        raw_all.extend(recs)
        trunc += sum("exceed" in x for x in recs)
        byp = defaultdict(list)
        for x in recs:
            f = x.split(",")
            if len(f) > 7 and f[1].startswith("RP_") and f[7].isdigit():
                byp[int(f[7])].append(f)
        for lp, kind in ports.items():
            fs = byp.get(lp, [])
            kinds = [f[1] for f in fs]
            complete = (
                "RP_EVENT_ENTRY" in kinds
                and "RP_EVENT_EXIT" in kinds
                and "RP_RULE_VM_EXIT" in kinds
            )
            mn = [f[3] for f in fs if f[1] == "RP_CMD_BYTECODE"]
            if not complete:
                status["incomplete"] += 1
                per_req[lp] = "incomplete"
                continue
            stt, e = replay(ins, mn)
            status[stt] += 1
            if stt != "exact" and status[stt] <= 2:
                run.w(f"replay {stt} for {kind} request on port {lp}: {' '.join(mn)}")
            per_req[lp] = kind
            streams.setdefault(len(mn), mn)
            for pc, d in e:
                edges[(kind, pc, d)] += 1
        run.w(
            f"batch {b}: {len(chunk)} requests ({Counter(chunk)}); {len(recs)} records; "
            f"replay {dict(Counter(per_req[p] if per_req.get(p) == 'incomplete' else 'ok' for p in ports))}"
        )
    r.call("DELETE", f"{RP}/~Common~{name}", note="delete")
    gone = not run.exists("ltm rule-profiler", name)
    run.w(
        f"CLEANUP-PROOF ltm rule-profiler {name} = {'absent (ok)' if gone else 'STILL PRESENT (FAIL)'}"
    )
    side = run.path.with_name(f"{run.path.stem}.branch-records.txt")
    side.write_text("\n".join(raw_all) + "\n", encoding="utf-8")
    run.section("S3 results")
    run.w(
        f"profiler records: {len(raw_all)} -> {side.name}; truncation notices {trunc}"
    )
    for n, mn in sorted(streams.items()):
        run.w(f"observed bytecode stream ({n} instructions): {' '.join(mn)}")
    run.w(f"client tally (kind, HTTP status): {dict(client)}")
    run.w(f"origin tally (first path segment): {dict(TALLY)}")
    run.w(f"replay status per request: {dict(status)}")
    sites = sorted({pc for _, pc, _ in edges})
    for pc in sites:
        t = sum(v for (k, p, d), v in edges.items() if p == pc and d == "taken")
        f = sum(v for (k, p, d), v in edges.items() if p == pc and d == "fall")
        by_kind = {
            k: {d: v for (kk, p, d), v in edges.items() if kk == k and p == pc}
            for k in ("api", "other")
        }
        evals = t + f
        run.w(
            f"RESULT S3 branch site pc {pc} ({ins[pc][0]} -> {ins[pc][2]}, fall-through {pc + ins[pc][1]}): "
            f"evaluations {evals}; taken {t} "
            f"({100 * t / evals:.1f}%); fallthrough {f} ({100 * f / evals:.1f}%); by request kind {by_kind}"
        )


# S4 ----------------------------------------------------------------------------------------------
def cost_run(
    run: Run, r: rr.Rest, sizes=(0, 50, 200, 1000), reqs: int = 40, label: str = ""
) -> None:
    run.section(f"S4{label}: timing cycles against the in-rule microsecond clock")
    run.tmsh("grep -m1 'cpu MHz' /proc/cpuinfo; grep -c ^processor /proc/cpuinfo")
    sp = f"/mgmt/tm/ltm/rule/~Common~{N}cost/stats"
    rows = []
    for n in sizes:
        r.call(
            "POST",
            "/mgmt/tm/ltm/rule",
            {"command": "reset-stats", "name": f"/Common/{N}cost"},
            show=200,
        )
        t0 = rr.utc_now(60)  # this host runs ~17 s ahead of the appliance
        c = http.client.HTTPConnection(BIG, VIP_C, timeout=10)
        for k in range(reqs):
            get_one(VIP_C, f"/c/{n}/{k}", conn=c)
        c.close()
        time.sleep(2)
        _st, p = r.call(
            "GET",
            sp,
            show=1200,
            note=f"after {reqs} requests with n={n} on one connection",
        )
        e = next(iter(p["entries"].values()))["nestedStats"]["entries"]
        lines = rest_log(r, t0, "FU21SRC|cost|")
        dts = [int(line.rsplit("|", 1)[1]) for line in lines if f"|cost|{n}|" in line][
            -reqs:
        ]
        tm = Counter(
            re.search(r"tmm(\d*)\[", line).group(1) or "0"
            for line in lines
            if f"|cost|{n}|" in line
        )
        row = {
            "n": n,
            "execs": e["totalExecutions"]["value"],
            "avg": e["avgCycles"]["value"],
            "minc": e["minCycles"]["value"],
            "maxc": e["maxCycles"]["value"],
            "us_mean": statistics.mean(dts) if dts else None,
            "us_med": statistics.median(dts) if dts else None,
            "logged": len(dts),
            "tmm": dict(tm),
        }
        rows.append(row)
        run.w(
            f"n={n}: executions {row['execs']}; cycles avg {row['avg']} min {row['minc']} max {row['maxc']}; "
            f"in-rule clicks delta mean {row['us_mean']:.1f} us median {row['us_med']} over {row['logged']} "
            f"logged requests on TMM {row['tmm']}; avg cycles / {MHZ} MHz = {row['avg'] / MHZ:.1f} us"
        )
    xs = [x["n"] for x in rows]

    def slope(ys):
        mx, my = statistics.mean(xs), statistics.mean(ys)
        return sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sum(
            (x - mx) ** 2 for x in xs
        )

    sc = slope([x["avg"] for x in rows])
    su = slope([x["us_mean"] for x in rows])
    run.w(
        f"RESULT S4{label}: slope {sc:.1f} cycles/iteration = {sc / MHZ * 1000:.1f} ns at {MHZ} MHz; in-rule clock slope "
        f"{su * 1000:.1f} ns/iteration; ratio {sc / MHZ / su:.3f}; executions {[x['execs'] for x in rows]}"
    )


# S5 ----------------------------------------------------------------------------------------------
def latency_run(run: Run, r: rr.Rest, count: int = 12) -> None:
    run.section("S5: cross-leg event times against packet ground truth")
    pcap = f"/tmp/fu21_src1_{int(time.time())}.pcap"
    td = subprocess.Popen(
        [
            "sudo",
            "-n",
            "tcpdump",
            "-i",
            "eth0",
            "-nn",
            "-s",
            "400",
            "-U",
            "-w",
            pcap,
            f"host {BIG} and (port {VIP_L} or port {ORIGIN})",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    time.sleep(2)
    t0 = rr.utc_now(60)  # this host runs ~17 s ahead of the appliance
    sent = []
    for i in range(count):
        delay = 200 if i % 2 == 0 else 50
        rid = f"L{i:02d}"
        ts = time.time()
        st, lp = get_one(
            VIP_L,
            f"/lat/{delay}/{rid}",
            headers={"X-Req-Id": rid, "Connection": "close"},
        )
        sent.append((rid, delay, lp, ts, st))
        time.sleep(0.3)
    time.sleep(2)
    td.terminate()
    td.wait()
    run.w(
        f"client requests (id, origin delay ms, client port, send time, status): {sent}"
    )
    p = subprocess.run(
        ["sudo", "-n", "tcpdump", "-r", pcap, "-nn", "-tt", "-A"],
        check=False,
        capture_output=True,
        text=True,
    )
    subprocess.run(["sudo", "-n", "rm", "-f", pcap], check=False)
    pkts = []  # (time, src, dst, payload)
    cur = None
    for line in p.stdout.splitlines():
        m = re.match(r"^(\d+\.\d+) IP (\S+) > (\S+): .*length (\d+)", line)
        if m:
            cur = [float(m[1]), m[2], m[3].rstrip(":"), int(m[4]), ""]
            pkts.append(cur)
        elif cur is not None:
            cur[4] += line
    lines = rest_log(r, t0, "FU21SRC|lat|")
    side = run.path.with_name(f"{run.path.stem}.latency.txt")
    rid_re = re.compile(r"X-Req-Id: (L\d+)")

    def tag(pl: str) -> str:
        m = rid_re.search(pl)
        return (f"rid={m[1]}" if m else "") + (
            " HTTP-RESPONSE" if "HTTP/1.1 200" in pl else ""
        )

    meta = [f"{t:.6f} {s} > {d} len {n} {tag(pl)}" for t, s, d, n, pl in pkts if n]
    side.write_text(
        "# packet metadata (this host's clock; payload bytes omitted)\n"
        + "\n".join(meta)
        + "\n# in-rule event lines read over REST\n"
        + "\n".join(lines)
        + "\n# origin (id, receive, send; this host's clock)\n"
        + "\n".join(
            f"{a} {b:.6f} {c:.6f}" for a, b, c in ORIGIN_LOG if a.startswith("L")
        )
        + "\n",
        encoding="utf-8",
    )
    run.w(
        f"{len(pkts)} packets, {len(meta)} with payload; {len(lines)} event lines over REST -> {side.name}"
    )
    ev = defaultdict(dict)
    tup = defaultdict(dict)
    for line in lines:
        f = line.split("FU21SRC|lat|", 1)[1].split("|")
        ev[f[2]][f[1]] = int(f[0]) / 1e6
        tup[f[2]][f[1]] = f[4]
    ogn = {a: (b, c) for a, b, c in ORIGIN_LOG}
    lo, hi = [], []
    rows = []
    for rid, delay, lp, ts, st in sent:
        e = ev.get(rid, {})
        c_req = next(
            (
                t
                for t, s, d, n, pl in pkts
                if d == f"{BIG}.{VIP_L}"
                and s.endswith(f".{lp}")
                and f"X-Req-Id: {rid}" in pl
            ),
            None,
        )
        c_rsp = next(
            (
                t
                for t, s, d, n, pl in pkts
                if s == f"{BIG}.{VIP_L}"
                and d.endswith(f".{lp}")
                and "HTTP/1.1 200" in pl
            ),
            None,
        )
        s_req_p = next(
            (
                (t, s)
                for t, s, d, n, pl in pkts
                if d == f"{HOST}.{ORIGIN}" and f"X-Req-Id: {rid}" in pl
            ),
            None,
        )
        s_req, s_src = s_req_p if s_req_p else (None, "")
        s_rsp = next(
            (
                t
                for t, s, d, n, pl in pkts
                if s == f"{HOST}.{ORIGIN}" and d == s_src and "HTTP/1.1 200" in pl
            ),
            None,
        )
        need = (
            "HTTP_REQUEST",
            "HTTP_REQUEST_SEND",
            "HTTP_RESPONSE",
            "HTTP_RESPONSE_RELEASE",
        )
        if not all(k in e for k in need) or None in (c_req, c_rsp, s_req, s_rsp):
            run.w(
                f"{rid}: incomplete (events {sorted(e)}; packets c_req {c_req} c_rsp {c_rsp} s_req {s_req} s_rsp {s_rsp})"
            )
            continue
        snat = tup[rid].get("SERVER_CONNECTED", "").split("-")[0]
        link = snat.replace(":", ".") == s_src
        lo += [c_req - e["HTTP_REQUEST"], s_rsp - e["HTTP_RESPONSE"]]
        hi += [s_req - e["HTTP_REQUEST_SEND"], c_rsp - e["HTTP_RESPONSE_RELEASE"]]
        big_srv = (e["HTTP_RESPONSE"] - e["HTTP_REQUEST_SEND"]) * 1000
        pkt_srv = (s_rsp - s_req) * 1000
        big_cli = (e["HTTP_RESPONSE_RELEASE"] - e["HTTP_REQUEST"]) * 1000
        pkt_cli = (c_rsp - c_req) * 1000
        o = ogn.get(rid)
        org = (o[1] - o[0]) * 1000 if o else float("nan")
        rows.append((rid, delay, link, big_srv, pkt_srv, big_cli, pkt_cli, org))
        run.w(
            f"{rid}: delay {delay} ms; server leg linked by SNAT tuple {snat} = packet source {s_src}: {link}; "
            f"BIG-IP HTTP_REQUEST_SEND->HTTP_RESPONSE {big_srv:.2f} ms vs server-leg packets {pkt_srv:.2f} ms; "
            f"BIG-IP HTTP_REQUEST->HTTP_RESPONSE_RELEASE {big_cli:.2f} ms vs client-leg packets {pkt_cli:.2f} ms; "
            f"origin receive->send {org:.2f} ms"
        )
    if rows:
        olo, ohi = max(lo), min(hi)
        ds = [abs(a - b) for _, _, _, a, b, _, _, _ in rows] + [
            abs(a - b) for _, _, _, _, _, a, b, _ in rows
        ]
        run.w(
            f"RESULT S5: {len(rows)}/{count} requests correlated; legs linked {sum(x[2] for x in rows)}/{len(rows)}; "
            f"clock offset (this host minus appliance) bounded to [{olo:.4f}, {ohi:.4f}] s "
            f"(width {1000 * (ohi - olo):.2f} ms, consistent {olo <= ohi}); interval disagreement "
            f"max {max(ds):.2f} ms median {statistics.median(ds):.2f} ms"
        )
    run.tmsh("date +%s.%N", timeout=30)
    run.w(f"this host after ssh date: {time.time():.6f}")


def main() -> None:
    import sys

    only_cost = sys.argv[1:] == ["cost"]
    run = Run(
        CASE + ("-repeat" if only_cost else ""),
        "source costs, branch percentages and cross-leg latency",
    )
    run.inventory()
    spec = load_spec()
    srv = http.server.ThreadingHTTPServer(("0.0.0.0", ORIGIN), Origin)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    sink = Sink(HSL_P)
    run.w(f"origin on {HOST}:{ORIGIN}; profiler collector on {HOST}:{HSL_P}")
    run.section("setup (root over ssh/tmsh)")

    def pool(name, port):
        return (
            "ltm pool",
            name,
            f"ltm pool /Common/{name} {{\n    members {{ {HOST}:{port} {{ address {HOST} }} }}\n}}\n",
        )

    def vs(name, port, rule):
        return (
            "ltm virtual",
            name,
            (
                f"ltm virtual /Common/{name} {{\n    destination {BIG}:{port}\n    ip-protocol tcp\n"
                f"    mask 255.255.255.255\n    pool /Common/{N}origin\n    profiles {{ /Common/tcp {{ }} /Common/http {{ }} }}\n"
                f"    rules {{ /Common/{rule} }}\n    source 0.0.0.0/0\n    source-address-translation {{ type automap }}\n}}\n"
            ),
        )

    objs = [
        pool(f"{N}origin", ORIGIN),
        pool(f"{N}hsl_pool", HSL_P),
        (
            "sys log-config destination remote-high-speed-log",
            f"{N}hsl",
            f"sys log-config destination remote-high-speed-log /Common/{N}hsl {{\n    pool-name /Common/{N}hsl_pool\n    protocol tcp\n}}\n",
        ),
        (
            "sys log-config publisher",
            f"{N}pub",
            f"sys log-config publisher /Common/{N}pub {{\n    destinations {{ /Common/{N}hsl {{ }} }}\n}}\n",
        ),
        (
            "ltm rule",
            f"{N}branch",
            f"ltm rule /Common/{N}branch {{\n{BRANCH_BODY}\n}}\n",
        ),
        ("ltm rule", f"{N}cost", f"ltm rule /Common/{N}cost {{\n{COST_BODY}\n}}\n"),
        ("ltm rule", f"{N}lat", f"ltm rule /Common/{N}lat {{\n{lat_body()}\n}}\n"),
        vs(f"{N}vs_b", VIP_B, f"{N}branch"),
        vs(f"{N}vs_c", VIP_C, f"{N}cost"),
        vs(f"{N}vs_l", VIP_L, f"{N}lat"),
    ]
    for kind, name, text in objs:
        ok, _ = run.merge(kind, name, write_conf(CASE, f"{name}.conf", text))
        if not ok:
            raise SystemExit(f"{name} rejected")
    run.extra_cleanup.append(
        (
            "stop the probe profiler if still running",
            f"tmsh stop ltm rule-profiler {N}rp 2>/dev/null; tmsh list ltm rule-profiler one-line | grep -c {N}",
        )
    )
    r = rr.make_user(run, "src", "resource-admin")
    rr.auth(r)
    try:
        if only_cost:
            for k in range(3):
                cost_run(
                    run, r, sizes=(0, 250, 500, 1000, 2000), label=f" round {k + 1}"
                )
            return
        run.section("S1: deployed revision at start")
        d0, g0 = rule_snapshot(r, f"{N}branch", "start")
        for i in range(4):
            get_one(VIP_B, f"/warm/{i}")
        recs = capture_bytecode(run, f"{N}branch")
        _st, p = r.call(
            "GET",
            f"/mgmt/tm/ltm/rule/~Common~{N}branch",
            show=0,
            note="source for capture match",
        )
        rule_src = p.get("apiAnonymous", "")
        mine = [
            x
            for x in recs
            if bytes.fromhex(x["source_hex"]).decode() in rule_src
            and "fu21_src1_marker" in bytes.fromhex(x["source_hex"]).decode()
        ]
        run.w(
            f"captured {len(recs)} resident bodies; {len(mine)} with the HTTP_REQUEST body of this revision; "
            f"distinct code streams {len({x['code_hex'] for x in mine})}"
        )
        if not mine:
            raise SystemExit("no resident body captured")
        ins = listing(run, mine[0], spec)
        TALLY.clear()
        branch_run(run, r, sink, ins, rule_src)
        d1, g1 = rule_snapshot(r, f"{N}branch", "end")
        run.w(
            f"RESULT S1: revision unchanged across the capture {d0 == d1 and g0 == g1} (generation {g0}, sha256 {d0})"
        )
        cost_run(run, r)
        latency_run(run, r)
    finally:
        if r.token:
            r.call(
                "DELETE",
                f"/mgmt/shared/authz/tokens/{r.token}",
                note="revoke own token",
            )
        sink.stop.set()
        srv.shutdown()


if __name__ == "__main__":
    main()
