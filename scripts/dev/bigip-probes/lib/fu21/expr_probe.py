# SPDX-License-Identifier: AGPL-3.0-or-later
"""LOAD-2 arithmetic completion and RE-3 equality-tier probes.

One rule per literal braced expression. Each rule evaluates the expression in
RULE_INIT (runs at load on every TMM while the rule is unattached) and in
CLIENT_ACCEPTED (runs once the rule is attached to the probe's TCP-only
virtual and a client connects). Load acceptance is recorded per rule before
any evaluation is read.

    python3 expr_probe.py load2|re3 [--reps N]
"""

from __future__ import annotations

import argparse
import socket
import time

from lab import PREFIX, Run, write_conf

VIP = ("192.168.9.24", 19951)

LOAD2 = [
    ("m1", "1 % 1.5"),
    ("m2", "1.5 % 1"),
    ("m3", "1 % 0.0"),
    ("c1", "5 % 2"),
    ("c2", "1 / 1.5"),
    ("s1", "0 && (1 % 1.5)"),
    ("s2", "1 || (1 % 1.5)"),
    ("r1", "1 && (1 % 1.5)"),
    ("r2", "0 || (1 % 1.5)"),
]


def re3_cases() -> list[tuple[str, str]]:
    ops_m = [("m", "matches"), ("g", "matches_glob"), ("r", "matches_regex")]
    ops_e = [("eqw", "equals"), ("eq", "eq"), ("ee", "==")]
    out = []
    for mk, m in ops_m:
        for ek, e in ops_e:
            out += [
                (f"{mk}_{ek}_a0", f"{{a}} {m} {{a}} {e} 1"),
                (f"{mk}_{ek}_a1", f"({{a}} {m} {{a}}) {e} 1"),
                (f"{mk}_{ek}_a2", f"{{a}} {m} ({{a}} {e} 1)"),
                (f"{mk}_{ek}_b0", f"1 {e} {{a}} {m} {{a}}"),
                (f"{mk}_{ek}_b1", f"(1 {e} {{a}}) {m} {{a}}"),
                (f"{mk}_{ek}_b2", f"1 {e} ({{a}} {m} {{a}})"),
            ]
    return out


RULE = """ltm rule /Common/{name} {{
when RULE_INIT {{
    set tc [catch {{TMM::cmp_unit}} tmm]
    set eb [catch {{set ::errorCode}} ec_before]
    set code [catch {{expr {{{expr}}}}} result]
    set ea [catch {{set ::errorCode}} ec_after]
    log local0. "FU21|{tag}|{cid}|RULE_INIT|tmm=$tc/$tmm|code=$code|result=<$result>|errorCode_before=$eb/<$ec_before>|errorCode_after=$ea/<$ec_after>|patchlevel=<[info patchlevel]>"
}}
when CLIENT_ACCEPTED {{
    set eb [catch {{set ::errorCode}} ec_before]
    set code [catch {{expr {{{expr}}}}} result]
    set ea [catch {{set ::errorCode}} ec_after]
    log local0. "FU21|{tag}|{cid}|CLIENT_ACCEPTED|tmm=[TMM::cmp_unit]|cport=[TCP::client_port]|code=$code|result=<$result>|errorCode_before=$eb/<$ec_before>|errorCode_after=$ea/<$ec_after>|patchlevel=<[info patchlevel]>"
}}
}}
"""


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("suite", choices=["load2", "re3"])
    ap.add_argument("--reps", type=int, default=2)
    a = ap.parse_args()
    if a.suite == "load2":
        cases, tag, pid, title = (
            LOAD2,
            "L2C",
            "LOAD-2-arith",
            "LOAD-2 arithmetic completion",
        )
    else:
        cases, tag, pid, title = (
            re3_cases(),
            "R3E",
            "RE-3-equality",
            "RE-3 equality tier",
        )
    case_dir = pid
    run = Run(pid, title)
    run.inventory()

    vs = f"{PREFIX}{tag.lower()}_vs"
    run.section("setup: rules (each loaded alone; RULE_INIT runs unattached)")
    loaded = []
    for cid, expr in cases:
        name = f"{PREFIX}{tag.lower()}_{cid}"
        conf = write_conf(
            case_dir,
            f"{name}.conf",
            RULE.format(name=name, expr=expr, tag=tag, cid=cid),
        )
        run.w(f"-- case {cid}: expr {{{expr}}}")
        mark = run.log_mark()
        ok, _ = run.merge("ltm rule", name, conf)
        run.log_since(
            mark,
            f"FU21\\|{tag}\\|{cid}\\||{name}",
            label=f"RULE_INIT and load messages for {cid}",
        )
        if ok:
            loaded.append(name)

    run.section("setup: TCP-only virtual (no pool), all accepted rules attached")
    vconf = write_conf(
        case_dir,
        f"{vs}.conf",
        f"ltm virtual /Common/{vs} {{\n    destination 192.168.9.24:{VIP[1]}\n    ip-protocol tcp\n"
        f"    mask 255.255.255.255\n    profiles {{ tcp {{ }} }}\n    source 0.0.0.0/0\n}}\n",
    )
    ok, _ = run.merge("ltm virtual", vs, vconf)
    if not ok:
        raise SystemExit("virtual rejected")
    run.modify(f"tmsh modify ltm virtual {vs} rules {{ {' '.join(loaded)} }}")
    run.tmsh(f"tmsh list ltm virtual {vs} rules")

    for rep in range(1, a.reps + 1):
        run.section(
            f"traffic rep {rep}: one TCP connect from client, held 500 ms, closed"
        )
        mark = run.log_mark()
        t0 = time.time()
        s = socket.create_connection(VIP, timeout=5)
        cport = s.getsockname()[1]
        time.sleep(0.5)
        s.close()
        run.w(
            f"client: connected from 192.168.9.80:{cport} at {t0:.3f}, closed after 500 ms"
        )
        run.log_since(
            mark, f"FU21\\|{tag}\\||TCL error", label=f"CLIENT_ACCEPTED lines rep {rep}"
        )

    run.modify(f"tmsh modify ltm virtual {vs} rules none")


if __name__ == "__main__":
    main()
