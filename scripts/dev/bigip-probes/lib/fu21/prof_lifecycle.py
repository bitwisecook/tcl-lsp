# SPDX-License-Identifier: AGPL-3.0-or-later
"""PROF-2: managed `ltm rule-profiler` lifecycle over iControl REST.

The editor identity is a disposable `resource-admin` user, the smallest single
role that can create, start, stop and delete a profiler and read
/var/log/ltm over REST (see bigip-21-rest-api-roles.md). Root over ssh/tmsh
only builds the traffic fixture, checks state and tears down.

Records go to probe-owned high-speed-log publishers whose pools are TCP
collectors on this host (two, so overlapping profilers are distinguishable).
Each request uses its own TCP connection; records are matched to requests by
the client port in the record's flow tuple.

  P0  partial setup     rejected creates leave nothing behind
  P1  normal            create, start, traffic, stop, collect, delete
  P2  expiry            short period; idle before the first match; requests
                        inside and after the period; no stop; then a stop
                        after expiry and a restart
  P3  disconnect        session 1 starts a capture and abandons its token;
                        session 2 discovers, inspects, stops, collects, deletes
  P4  duplicates        start twice, stop twice
  P5  overlap           two profilers on the same virtual and rule
  P6  delete running    delete without stop
"""

from __future__ import annotations

import http.client
import re
import socket
import threading
import time

import rest_api_roles as rr
from lab import PREFIX, Run, write_conf

CASE = "PROF-2-lifecycle"
N = PREFIX + "p2_"
VIP = ("192.168.9.24", 19958)
HSL = {"a": 19986, "b": 19985}
RULE, VS = f"{N}rule", f"{N}vs"
RP = "/mgmt/tm/ltm/rule-profiler"


class Sink:
    def __init__(self, port: int):
        self.port, self.records, self.lock = port, [], threading.Lock()
        self.arrivals: list[tuple[float, int]] = []
        self.stamped: list[tuple[float, str]] = []
        self.stop = threading.Event()
        threading.Thread(target=self._serve, daemon=True).start()

    def _serve(self):
        ls = socket.socket()
        ls.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        ls.bind(("0.0.0.0", self.port))
        ls.listen(8)
        ls.settimeout(0.5)
        while not self.stop.is_set():
            try:
                s, _ = ls.accept()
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
                now = time.time()
                new = [p.decode("utf-8", "replace") for p in parts if p]
                self.records.extend(new)
                self.stamped.extend((now, x) for x in new)
                self.arrivals.append((now, len(new)))
        s.close()

    def mark(self) -> int:
        with self.lock:
            return len(self.records)

    def since(self, m: int) -> list[str]:
        with self.lock:
            return self.records[m:]


TMM_OF: dict[int, str] = {}


def request(
    tag: str, conn: http.client.HTTPConnection | None = None
) -> tuple[int, float]:
    c = conn or http.client.HTTPConnection(*VIP, timeout=5)
    if c.sock is None:
        c.connect()
    port = c.sock.getsockname()[1]
    t = time.time()
    c.request("GET", f"/p2/{tag}", headers={} if conn else {"Connection": "close"})
    r = c.getresponse()
    r.read()
    TMM_OF[port] = r.getheader("X-TMM", "?")
    if not conn:
        c.close()
    return port, t


def by_port(recs: list[str]) -> dict[int, list[str]]:
    out: dict[int, list[str]] = {}
    for r in recs:
        f = r.split(",")
        if len(f) >= 8 and f[1].startswith("RP_") and f[7].isdigit():
            out.setdefault(int(f[7]), []).append(r)
    return out


class Lab:
    def __init__(self, run: Run, r: rr.Rest, sinks: dict[str, Sink]):
        self.run, self.r, self.sinks = run, r, sinks
        self.t0 = rr.utc_now(2)

    def create(self, name: str, pub: str, period: int, note: str = "", **over) -> int:
        body = {
            "name": name,
            "partition": "Common",
            "vsFilter": [f"/Common/{VS}"],
            "ruleFilter": [f"/Common/{RULE}"],
            "eventFilter": ["HTTP_REQUEST"],
            "occMask": ["event", "rule"],
            "period": period,
            "publisher": f"/Common/{N}pub_{pub}",
            "state": "enabled",
        }
        body.update(over)
        if (("ltm rule-profiler", name)) not in self.run.owned:
            self.run.require_absent("ltm rule-profiler", name)
            self.run.owned.append(("ltm rule-profiler", name))
        st, _ = self.r.call("POST", RP, body, note=note or "create")
        return st

    def cmd(self, name: str, command: str, note: str = "") -> int:
        st, _ = self.r.call(
            "POST",
            RP,
            {"command": command, "name": f"/Common/{name}"},
            note=note or command,
        )
        return st

    def read(self, name: str, note: str = "readback") -> int:
        st, _ = self.r.call("GET", f"{RP}/~Common~{name}", show=700, note=note)
        self.r.call("GET", f"{RP}/~Common~{name}/stats", show=300, note="runtime stats")
        return st

    def notices(self, label: str) -> list[str]:
        _st, p = self.r.call(
            "GET",
            f"/mgmt/tm/sys/log/ltm/stats?options=range,{self.t0}",
            show=0,
            note=f"profiler notices ({label})",
        )
        lines = [line for line in rr.log_lines(p) if "profiler" in line.lower()]
        self.run.block("\n".join(lines[-12:]) or "(none)")
        self.t0 = rr.utc_now(1)
        return lines

    def delete(self, name: str) -> int:
        st, _ = self.r.call("DELETE", f"{RP}/~Common~{name}", note="delete")
        gone = not self.run.exists("ltm rule-profiler", name)
        self.run.w(
            f"CLEANUP-PROOF ltm rule-profiler {name} = {'absent (ok)' if gone else 'STILL PRESENT (FAIL)'}"
        )
        return st

    def traffic(
        self, tags: list[str], gap: float = 0.0, conn=None
    ) -> dict[str, tuple[int, float]]:
        out = {}
        for t in tags:
            out[t] = request(t, conn)
            self.run.w(
                f"client {self.ts(out[t][1])} GET /p2/{t} from port {out[t][0]} "
                f"({'keep-alive' if conn else 'new connection'}; X-TMM {TMM_OF.get(out[t][0])})"
            )
            if gap:
                time.sleep(gap)
        return out

    @staticmethod
    def ts(t: float) -> str:
        return time.strftime("%H:%M:%S", time.gmtime(t)) + f".{int(t % 1 * 1000):03d}Z"

    def collect(
        self,
        sink: str,
        mark: int,
        reqs: dict[str, tuple[int, float]],
        wait: float,
        label: str,
    ) -> dict:
        time.sleep(wait)
        recs = self.sinks[sink].since(mark)
        bp = by_port(recs)
        if len({p for p, _ in reqs.values()}) < len(reqs):
            # keep-alive: several requests share a port; split by RP_EVENT_ENTRY
            got = {}
            ports = {p for p, _ in reqs.values()}
            for p in ports:
                ent = [r for r in bp.get(p, []) if ",RP_EVENT_ENTRY," in r]
                tags = [t for t, (q, _) in reqs.items() if q == p]
                run_w = f"port {p}: {len(ent)} HTTP_REQUEST entries for {len(tags)} requests"
                self.run.w(run_w)
                ts = [int(r.split(",")[0]) for r in ent]
                self.run.w(f"  entry timestamps (us, appliance clock): {ts}")
                for i, t in enumerate(tags):
                    got[t] = "?"
            got["entries"] = sum(
                len([r for r in bp.get(p, []) if ",RP_EVENT_ENTRY," in r])
                for p in ports
            )
        else:
            got = {t: len(bp.get(p, [])) for t, (p, _) in reqs.items()}
        other = sum(
            len(v) for p, v in bp.items() if p not in {p for p, _ in reqs.values()}
        )
        self.run.w(
            f"{label}: collector {sink} received {len(recs)} records; per request {got}; "
            f"records for other ports {other}"
        )
        self.run.block(
            "\n".join(recs[:6] + (["..."] if len(recs) > 12 else []) + recs[-6:])
            if recs
            else "(none)"
        )
        return got


def p0(lab: Lab) -> None:
    run = lab.run
    run.section("P0: partial setup")
    for name, over, what in (
        (f"{N}rp_badpub", {"publisher": f"/Common/{N}nopub"}, "nonexistent publisher"),
        (f"{N}rp_badvs", {"vsFilter": [f"/Common/{N}novs"]}, "nonexistent virtual"),
        (f"{N}rp_zero", {"period": 0}, "period 0"),
        (f"{N}rp_p50", {"period": 50}, "period 50 ms"),
    ):
        period = over.pop("period", 1000)
        st = lab.create(name, "a", period, note=f"create with {what}", **over)
        rd, _ = lab.r.call("GET", f"{RP}/~Common~{name}", show=300, note="readback")
        run.w(f"RESULT P0 {what}: create {st}; readback {rd}")
        if rd == 200:
            lab.delete(name)
    st = lab.cmd(f"{N}rp_never", "start", note="start a profiler that does not exist")
    run.w(f"RESULT P0 start missing: {st}")


def p1(lab: Lab) -> None:
    run = lab.run
    run.section("P1: normal lifecycle")
    name = f"{N}rp_norm"
    lab.create(name, "a", 60000)
    lab.read(name)
    m = lab.sinks["a"].mark()
    lab.cmd(name, "start")
    reqs = lab.traffic(["n1", "n2", "n3"])
    lab.collect("a", m, reqs, 3, "before stop")
    lab.cmd(name, "stop")
    got = lab.collect("a", m, reqs, 6, "after stop")
    lab.notices("P1")
    st = lab.delete(name)
    run.w(f"RESULT P1: per-request records {got}; delete {st}")


def p2(lab: Lab) -> None:
    run = lab.run
    run.section("P2: timer expiry (period 3000 ms)")
    name = f"{N}rp_exp"
    lab.create(name, "a", 3000)
    m = lab.sinks["a"].mark()
    t_start = time.time()
    lab.cmd(name, "start")
    run.w("idle 5 s after start with no matching traffic")
    time.sleep(5)
    reqs = {}
    t_first = time.time()
    for tag, at in (("e0", 0.0), ("e1", 1.0), ("e2", 2.0), ("e3", 4.5), ("e4", 7.0)):
        time.sleep(max(0.0, t_first + at - time.time()))
        reqs.update(lab.traffic([tag]))
    run.w(
        f"first match {t_first - t_start:.1f} s after start; requests at +0, +1, +2, +4.5, +7 s"
    )
    lab.read(name, "readback after the period, no stop issued")
    got = lab.collect("a", m, reqs, 8, "15 s after first match, no stop issued")
    arrivals = [(lab.ts(t), n) for t, n in lab.sinks["a"].arrivals if t > t_start]
    run.w(f"record arrival times at collector (UTC, count): {arrivals}")
    lab.notices("P2 after expiry, before stop")
    run.section("P2: stop after expiry, then restart")
    st = lab.cmd(name, "stop", note="stop after expiry")
    got2 = lab.collect("a", m, reqs, 5, "after the late stop")
    m2 = lab.sinks["a"].mark()
    st2 = lab.cmd(name, "start", note="restart after expiry")
    r2 = lab.traffic(["e5"])
    lab.cmd(name, "stop")
    got3 = lab.collect("a", m2, r2, 6, "restart capture")
    lab.notices("P2 restart")
    lab.delete(name)
    run.section(
        "P2b: timer expiry on one TMM (one keep-alive connection, period 3000 ms)"
    )
    name = f"{N}rp_exp1"
    lab.create(name, "a", 3000)
    m3 = lab.sinks["a"].mark()
    lab.cmd(name, "start")
    c = http.client.HTTPConnection(*VIP, timeout=5)
    k0 = time.time()
    kreq = {}
    for tag, at in (
        ("k0", 0.0),
        ("k1", 1.0),
        ("k2", 2.0),
        ("k3", 2.8),
        ("k4", 3.5),
        ("k5", 5.0),
    ):
        time.sleep(max(0.0, k0 + at - time.time()))
        kreq.update(lab.traffic([tag], conn=c))
    c.close()
    run.w("requests at +0, +1, +2, +2.8, +3.5, +5 s on one connection")
    got4 = lab.collect("a", m3, kreq, 6, "keep-alive, no stop issued")
    lab.cmd(name, "stop")
    lab.delete(name)
    run.w(f"RESULT P2b: keep-alive single TMM: {got4}")
    run.w(
        f"RESULT P2: records without stop {got}; after late stop {got2}; late stop {st}; "
        f"restart {st2} -> {got3}"
    )


def p3(run: Run, sinks: dict[str, Sink], code: str) -> None:
    run.section("P3: client disconnect and recovery")
    s1 = rr.make_user(run, code, "resource-admin")
    rr.auth(s1)
    lab1 = Lab(run, s1, sinks)
    name = f"{N}rp_disc"
    lab1.create(name, "a", 600000, note="session 1 create")
    m = sinks["a"].mark()
    lab1.cmd(name, "start", note="session 1 start")
    reqs = lab1.traffic(["d1", "d2"])
    s1.call(
        "DELETE",
        f"/mgmt/shared/authz/tokens/{s1.token}",
        note="session 1 abandons its token",
    )
    tok = s1.token
    run.w("session 1 is gone: token revoked, client state dropped; traffic continues")
    s1.call("GET", f"{RP}/~Common~{name}", show=200, note="old token after revocation")
    reqs.update(lab1.traffic(["d3"]))
    time.sleep(2)
    run.section("P3: session 2 reconnects")
    s2 = rr.Rest(run, s1.user, code + "2")
    s2.password, s2.secrets = s1.password, dict(s1.secrets)
    s2.secrets[tok] = f"<token:{code}>"
    s2.call(
        "POST",
        "/mgmt/shared/authn/login",
        {"username": s1.user, "password": s1.password, "loginProviderName": "tmos"},
        auth="none",
        learn_token=True,
    )
    lab2 = Lab(run, s2, sinks)
    st, p = s2.call(
        "GET",
        f"{RP}?$select=name,period,state,vsFilter,publisher",
        show=1500,
        note="discover session-owned profilers by prefix",
    )
    found = [
        i["name"]
        for i in (p.get("items", []) if isinstance(p, dict) else [])
        if i["name"].startswith(N)
    ]
    run.w(f"discovered probe-owned profilers: {found}")
    lab2.read(name, "session 2 inspects")
    reqs.update(lab2.traffic(["d4"]))
    lab2.cmd(name, "stop", note="session 2 stops")
    got = lab2.collect("a", m, reqs, 6, "after recovery stop")
    lab2.notices("P3")
    st = lab2.delete(name)
    run.w(
        f"RESULT P3: discovered {name in found}; records per request {got}; delete {st}"
    )
    s2.call(
        "DELETE", f"/mgmt/shared/authz/tokens/{s2.token}", note="revoke session 2 token"
    )


def p4(lab: Lab) -> None:
    run = lab.run
    run.section("P4: duplicate start and stop")
    name = f"{N}rp_dup"
    lab.create(name, "a", 60000)
    m = lab.sinks["a"].mark()
    a, b = lab.cmd(name, "start"), lab.cmd(name, "start", note="duplicate start")
    reqs = lab.traffic(["u1"])
    c, d = lab.cmd(name, "stop"), lab.cmd(name, "stop", note="duplicate stop")
    got = lab.collect("a", m, reqs, 6, "after stops")
    lab.notices("P4")
    lab.delete(name)
    run.w(f"RESULT P4: start {a} start {b}; stop {c} stop {d}; records {got}")


def p5(lab: Lab) -> None:
    run = lab.run
    run.section("P5: overlapping profilers on the same virtual and rule")
    na, nb = f"{N}rp_ova", f"{N}rp_ovb"
    lab.create(na, "a", 60000)
    lab.create(nb, "b", 60000)
    ma, mb = lab.sinks["a"].mark(), lab.sinks["b"].mark()
    lab.cmd(na, "start")
    reqs1 = lab.traffic(["o1"])
    lab.cmd(nb, "start")
    reqs2 = lab.traffic(["o2", "o3"])
    lab.cmd(na, "stop")
    reqs3 = lab.traffic(["o4"])
    lab.cmd(nb, "stop")
    allr = {**reqs1, **reqs2, **reqs3}
    ga = lab.collect("a", ma, allr, 6, "profiler A (started first, stopped first)")
    gb = lab.collect("b", mb, allr, 0, "profiler B (started second, stopped last)")
    lab.notices("P5")
    lab.delete(na)
    lab.delete(nb)
    run.w(f"RESULT P5: A {ga}; B {gb}")


def p6(lab: Lab) -> None:
    run = lab.run
    run.section("P6: delete a running profiler")
    name = f"{N}rp_del"
    lab.create(name, "a", 60000)
    m = lab.sinks["a"].mark()
    lab.cmd(name, "start")
    reqs = lab.traffic(["x1"])
    st = lab.delete(name)
    after = lab.traffic(["x2"])
    got = lab.collect("a", m, {**reqs, **after}, 6, "after delete without stop")
    lab.notices("P6")
    run.w(f"RESULT P6: delete while running {st}; records {got}")


def main() -> None:
    run = Run(CASE, "managed rule-profiler lifecycle over iControl REST")
    run.inventory()
    sinks = {k: Sink(p) for k, p in HSL.items()}
    run.w(f"collectors: TCP on 192.168.9.80 ports {HSL}")
    run.section("setup (root over ssh/tmsh)")
    objs = []
    for k, port in HSL.items():
        objs += [
            (
                "ltm pool",
                f"{N}hsl_pool_{k}",
                f"ltm pool /Common/{N}hsl_pool_{k} {{\n    members {{ 192.168.9.80:{port} {{ address 192.168.9.80 }} }}\n}}\n",
            ),
            (
                "sys log-config destination remote-high-speed-log",
                f"{N}hsl_{k}",
                (
                    f"sys log-config destination remote-high-speed-log /Common/{N}hsl_{k} {{\n"
                    f"    pool-name /Common/{N}hsl_pool_{k}\n    protocol tcp\n}}\n"
                ),
            ),
            (
                "sys log-config publisher",
                f"{N}pub_{k}",
                f"sys log-config publisher /Common/{N}pub_{k} {{\n    destinations {{ /Common/{N}hsl_{k} {{ }} }}\n}}\n",
            ),
        ]
    objs += [
        (
            "ltm rule",
            RULE,
            (
                f"ltm rule /Common/{RULE} {{\nwhen HTTP_REQUEST {{\n"
                f"    HTTP::respond 200 content ok X-TMM [TMM::cmp_unit]\n}}\n}}\n"
            ),
        ),
        (
            "ltm virtual",
            VS,
            (
                f"ltm virtual /Common/{VS} {{\n    destination {VIP[0]}:{VIP[1]}\n    ip-protocol tcp\n"
                f"    mask 255.255.255.255\n    profiles {{ /Common/tcp {{ }} /Common/http {{ }} }}\n"
                f"    rules {{ /Common/{RULE} }}\n    source 0.0.0.0/0\n}}\n"
            ),
        ),
    ]
    for kind, name, text in objs:
        ok, _ = run.merge(kind, name, write_conf(CASE, f"{name}.conf", text))
        if not ok:
            raise SystemExit(f"{name} rejected")
    run.extra_cleanup.append(
        (
            "stop and delete any probe rule-profiler by prefix",
            (
                f"for p in $(tmsh list ltm rule-profiler one-line 2>/dev/null | grep -o '{N}rp_[a-z0-9_]*'); do "
                f"tmsh stop ltm rule-profiler $p; tmsh delete ltm rule-profiler $p; done; "
                f"tmsh list ltm rule-profiler one-line 2>/dev/null | grep -c {N}"
            ),
        )
    )
    r = rr.make_user(run, "pra", "resource-admin")
    rr.auth(r)
    lab = Lab(run, r, sinks)
    try:
        p0(lab)
        p1(lab)
        p2(lab)
        p4(lab)
        p5(lab)
        p6(lab)
    finally:
        if r.token:
            r.call(
                "DELETE",
                f"/mgmt/shared/authz/tokens/{r.token}",
                note="revoke own token",
            )
    p3(run, sinks, "prd")
    time.sleep(2)
    for k, s in sinks.items():
        side = run.path.with_name(f"{run.path.stem}.collector-{k}.txt")
        with s.lock:
            side.write_text(
                "".join(f"{Lab.ts(t)} {x}\n" for t, x in s.stamped), encoding="utf-8"
            )
        run.w(
            f"collector {k}: {len(s.stamped)} records with arrival time -> {side.name}"
        )
        s.stop.set()
    run.w(f"client port -> X-TMM: {TMM_OF}")


if __name__ == "__main__":
    main()
