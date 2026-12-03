# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Multi-step probes: TS-01 per-TMM state across a rule re-save; TS-08 partition reachability."""

import json
import os
import sys
import time
from pathlib import Path

import lab

RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
V = "http://192.168.9.24:19912"


def ts01():
    rule = (
        'when RULE_INIT { set static::n 1; log local0. "BNCts01|init|tmm=[TMM::cmp_unit]|n=$static::n|VERSION" }\n'
        'when CLIENT_ACCEPTED { incr static::n; set ::g $static::n; log local0. "BNCts01|conn|tmm=[TMM::cmp_unit]|n=$static::n|g=$::g|VERSION"\n'
        '    after 100 { log local0. "BNCts01|later|tmm=[TMM::cmp_unit]|n=$static::n|VERSION" } }'
    )
    objs = [
        ("ltm virtual", "/Common/bnc_vs"),
        ("ltm rule", "/Common/bnc_ra"),
        ("ltm pool", "/Common/bnc_pool"),
    ]
    lab.require_absent(*objs)
    lab.ensure_backend()
    res = {
        "rules": {"/Common/bnc_ra": rule.replace("VERSION", "v1")},
        "load": [],
        "traffic": [],
        "profiles": "tcp {} http {}",
    }
    try:
        mark = lab.log_mark()
        res["load"].append(
            dict(
                zip(
                    ("rc", "out"),
                    lab.load(
                        lab.POOL_CONF
                        + "ltm rule /Common/bnc_ra {\n"
                        + rule.replace("VERSION", "v1")
                        + "\n}\n"
                    ),
                )
            )
        )
        res["load"].append(
            dict(
                zip(("rc", "out"), lab.load(lab.vs_conf(["/Common/bnc_ra"]))),
                what="virtual",
            )
        )
        cmd = f"for i in $(seq 1 12); do curl -s -m5 -o /dev/null -w '%{{http_code}} ' {V}/c$i; done; echo"
        t = lab.client(cmd)
        res["traffic"].append(
            {"cmd": cmd, "rc": t.returncode, "out": t.stdout, "err": t.stderr}
        )
        time.sleep(1)
        res["load"].append(
            dict(
                zip(
                    ("rc", "out"),
                    lab.load(
                        "ltm rule /Common/bnc_ra {\n"
                        + rule.replace("VERSION", "v2")
                        + "\n}\n"
                    ),
                ),
                what="resave",
            )
        )
        time.sleep(1)
        t = lab.client(cmd)
        res["traffic"].append(
            {"cmd": cmd, "rc": t.returncode, "out": t.stdout, "err": t.stderr}
        )
        time.sleep(2)
        res["log"] = lab.tmm_lines(lab.log_since(mark, "BNCts01"), "BNCts01")
        res["errors"] = lab.log_since(mark, "TCL error")
    finally:
        res["cleanup"] = lab.delete(*objs)
    res["script"] = "ltm rule /Common/bnc_ra {\n" + rule + "\n}\n"
    return res


def ts01b():
    rule = (
        'when RULE_INIT { set static::n 1; log local0. "BNCts01b|init|tmm=[TMM::cmp_unit]|n=$static::n|VERSION" }\n'
        'when CLIENT_ACCEPTED { incr static::n; log local0. "BNCts01b|conn|tmm=[TMM::cmp_unit]|n=$static::n|VERSION"\n'
        '    after 100 { log local0. "BNCts01b|later|tmm=[TMM::cmp_unit]|n=$static::n|VERSION" } }'
    )
    objs = [
        ("ltm virtual", "/Common/bnc_vs"),
        ("ltm rule", "/Common/bnc_ra"),
        ("ltm pool", "/Common/bnc_pool"),
    ]
    lab.require_absent(*objs)
    lab.ensure_backend()
    res = {
        "rules": {"/Common/bnc_ra": rule.replace("VERSION", "v1")},
        "load": [],
        "traffic": [],
        "profiles": "tcp {} http {}",
    }
    cmd = (
        "for i in $(seq 1 12); do (sleep 0.5; printf 'GET /c HTTP/1.1\\r\\nHost: h\\r\\nConnection: close\\r\\n\\r\\n') "
        "| nc -w3 192.168.9.24 19912 | head -1 | tr -d '\\r'; done"
    )
    try:
        mark = lab.log_mark()
        res["load"].append(
            dict(
                zip(
                    ("rc", "out"),
                    lab.load(
                        lab.POOL_CONF
                        + "ltm rule /Common/bnc_ra {\n"
                        + rule.replace("VERSION", "v1")
                        + "\n}\n"
                    ),
                )
            )
        )
        res["load"].append(
            dict(
                zip(("rc", "out"), lab.load(lab.vs_conf(["/Common/bnc_ra"]))),
                what="virtual",
            )
        )
        t = lab.client(cmd)
        res["traffic"].append(
            {"cmd": cmd, "rc": t.returncode, "out": t.stdout, "err": t.stderr}
        )
        res["load"].append(
            dict(
                zip(
                    ("rc", "out"),
                    lab.load(
                        "ltm rule /Common/bnc_ra {\n"
                        + rule.replace("VERSION", "v2")
                        + "\n}\n"
                    ),
                ),
                what="resave",
            )
        )
        time.sleep(1)
        t = lab.client(cmd)
        res["traffic"].append(
            {"cmd": cmd, "rc": t.returncode, "out": t.stdout, "err": t.stderr}
        )
        time.sleep(2)
        res["log"] = lab.tmm_lines(lab.log_since(mark, "BNCts01b"), "BNCts01b")
        res["errors"] = lab.log_since(mark, "TCL error")
    finally:
        res["cleanup"] = lab.delete(*objs)
    res["script"] = "ltm rule /Common/bnc_ra {\n" + rule + "\n}\n"
    return res


def ts08():
    objs = [
        ("ltm rule", "/TenantA/bnc_rts08"),
        ("ltm rule", "/TenantA/bnc_rts08b"),
        ("ltm rule", "/TenantA/bnc_rts08c"),
        ("ltm pool", "/TenantB/web_b"),
        ("ltm pool", "/TenantA/web_a"),
        ("ltm node", "/TenantB/192.0.2.21"),
        ("ltm node", "/TenantA/192.0.2.22"),
        ("auth partition", "TenantA"),
        ("auth partition", "TenantB"),
    ]
    lab.require_absent(*objs)
    out = []
    try:
        for c in (
            "tmsh -q create auth partition TenantA",
            "tmsh -q create auth partition TenantB",
            "tmsh -q create ltm pool /TenantB/web_b members add { 192.0.2.21:80 }",
            "tmsh -q create ltm pool /TenantA/web_a members add { 192.0.2.22:80 }",
        ):
            out.append(
                f"SETUP $ {c}\n" + lab.bigip(c + " 2>&1; echo rc=$?").stdout.rstrip()
            )
        for name, body in (
            ("/TenantA/bnc_rts08", "when HTTP_REQUEST { pool web_b }"),
            ("/TenantA/bnc_rts08b", "when HTTP_REQUEST { pool web_a }"),
        ):
            rc, o = lab.load(f"ltm rule {name} {{\n{body}\n}}\n")
            out.append(
                f"LOAD rc={rc} ltm rule {name} {{ {body} }}\n"
                + "\n".join(
                    l
                    for l in o.splitlines()
                    if "Loading" not in l and "/var/tmp" not in l
                )
            )
        rc, o = lab.load(
            "ltm rule /TenantA/bnc_rts08c {\nwhen HTTP_REQUEST { pool bnq_no_such_pool_anywhere }\n}\n"
        )
        out.append(
            f"LOAD rc={rc} ltm rule /TenantA/bnc_rts08c {{ when HTTP_REQUEST {{ pool bnq_no_such_pool_anywhere }} }}\n"
            + "\n".join(
                l for l in o.splitlines() if "Loading" not in l and "/var/tmp" not in l
            )
        )
        for c in (
            "tmsh -q list ltm rule /TenantA/bnc_rts08",
            "tmsh -q list ltm rule /TenantA/bnc_rts08b",
            "tmsh -q delete ltm pool /TenantB/web_b",
            "tmsh -q delete ltm pool /TenantA/web_a",
            "tmsh -q list ltm pool /TenantB/web_b /TenantA/web_a one-line",
        ):
            out.append(
                f"APPLIANCE $ {c}\n"
                + lab.bigip(c + " 2>&1; echo rc=$?").stdout.rstrip()
            )
        lab.bigip(
            "tmsh -q create ltm pool /TenantB/web_b members add { 192.0.2.21:80 } 2>&1"
        )
        for name, body in (
            ("/TenantA/bnc_rts08", "when HTTP_REQUEST { pool /TenantB/web_b }"),
        ):
            rc, o = lab.load(f"ltm rule {name} {{\n{body}\n}}\n")
            out.append(
                f"LOAD rc={rc} ltm rule {name} {{ {body} }}\n"
                + "\n".join(
                    l
                    for l in o.splitlines()
                    if "Loading" not in l and "/var/tmp" not in l
                )
            )
        for c in ("tmsh -q delete ltm pool /TenantB/web_b",):
            out.append(
                f"APPLIANCE $ {c}\n"
                + lab.bigip(c + " 2>&1; echo rc=$?").stdout.rstrip()
            )
    finally:
        cl = lab.delete(*objs)
    return {
        "context": "tmm",
        "script": "ltm rule /TenantA/bnc_rts08 {\nwhen HTTP_REQUEST { pool web_b }\n}\n",
        "extra": out,
        "cleanup": cl,
    }


if __name__ == "__main__":
    for n in sys.argv[1:] or ["ts01", "ts08"]:
        r = globals()[n]()
        (RUNS / f"flow-{n}.json").write_text(json.dumps(r, indent=1))
        print("==", n, r.get("load"))
        for l in r.get("traffic", []):
            print(" T", l["out"].strip())
        for l in (
            r.get("log", [])
            + r.get("extra", [])
            + (r.get("errors") or [])
            + (r.get("cleanup") or [])
        ):
            print("  ", l[:250])
