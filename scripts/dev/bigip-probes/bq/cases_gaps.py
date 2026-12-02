# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Remaining 21.x gaps: TS-06 snatpool, F5-N11 cross-rule call, F5-N13 storage, Q17 persist, object-path run time,
Q13 SERVER_CLOSED under OneConnect, F5-N01 literal command acceptance. Run: python3 cases_gaps.py [name ...]"""

from __future__ import annotations

import json
import os
import sys
import time
from pathlib import Path

import lab

RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
V = "http://192.168.9.24:19912"
C = "curl -sS -m5 -w ' HTTP=%{http_code}\\n'"
RA, RB = "/Common/bnc_ra", "/Common/bnc_rb"


def save(name, r):
    (RUNS / f"gap-{name}.json").write_text(json.dumps(r, indent=1))
    print("==", name)
    for ld in r.get("load", []):
        if ld.get("rc") not in (0, 200):
            print("  LOAD", ld.get("what", ""), ld["rc"], ld["out"][-400:])
    for t in r.get("traffic", []):
        print("  T", t["rc"], (t["out"] + t["err"]).strip()[:300])
    for l in (
        r.get("log", [])
        + r.get("extra", [])
        + r.get("errors", [])[:4]
        + r.get("rst", [])
        + (r.get("cleanup") or [])
    ):
        print("  ", l[:300])


def ts06_snatpool():
    conf = "ltm snatpool /Common/bnc_snat {\n    members {\n        192.0.2.30\n        192.0.2.31\n    }\n}\n"
    lab.require_absent(("ltm snatpool", "/Common/bnc_snat"))
    try:
        rc, out = lab.load(conf)
        lst = lab.bigip(
            "tmsh -q list ltm snatpool /Common/bnc_snat 2>&1; tmsh -q list ltm snat-translation one-line 2>&1 | grep 192.0.2.3"
        ).stdout
    finally:
        cl = lab.delete(
            ("ltm snatpool", "/Common/bnc_snatpool_dummy"),
            ("ltm snatpool", "/Common/bnc_snat"),
            ("ltm snat-translation", "/Common/192.0.2.30"),
            ("ltm snat-translation", "/Common/192.0.2.31"),
        )
    return {
        "script": conf,
        "load": [{"rc": rc, "out": out}],
        "extra": [
            "APPLIANCE $ tmsh list ltm snatpool /Common/bnc_snat; tmsh list ltm snat-translation\n"
            + lst.rstrip()
        ],
        "cleanup": cl,
    }


def n11_cross_rule_call():
    out = {}
    # a: literal bare call of a proc that only another rule defines
    out["literal-bare"] = lab.run_case(
        {
            RA: 'proc p {} { return from-ra }\nwhen HTTP_REQUEST { log local0. "BNCn11|ra-own|[call p]" }',
            RB: 'when HTTP_REQUEST { log local0. "BNCn11|rb-literal-bare|[call p]"; HTTP::respond 200 content ok }',
        },
        [f"{C} {V}/a"],
        "BNCn11",
        pool=False,
    )
    # b: computed targets and rename from the other rule
    out["computed"] = lab.run_case(
        {
            RA: 'proc p {} { return from-ra }\nwhen HTTP_REQUEST { log local0. "BNCn11|ra-own|[call p]" }',
            RB: "when HTTP_REQUEST {\nforeach t {p bnc_ra::p /Common/bnc_ra::p Common/bnc_ra::p ::bnc_ra::p bnc_rb::p} {\n"
            'set c [catch {call $t} r]; log local0. "BNCn11|rb-computed|$t|$c|$r"\n}\n'
            'set rn rename; set c [catch {$rn p p2} r]; log local0. "BNCn11|rename-bare|$c|$r"\n'
            'set c [catch {$rn bnc_ra::p p2} r]; log local0. "BNCn11|rename-qualified|$c|$r"\n'
            'set c [catch {call bnc_ra::p} r]; log local0. "BNCn11|after-rename|$c|$r"\nHTTP::respond 200 content ok\n}',
        },
        [f"{C} {V}/a"],
        "BNCn11",
        pool=False,
    )
    # c: both rules define p; each bare call resolves where?
    out["same-tail"] = lab.run_case(
        {
            RA: 'proc p {} { return from-ra }\nwhen HTTP_REQUEST { log local0. "BNCn11|ra-bare|[call p]" }',
            RB: 'proc p {} { return from-rb }\nwhen HTTP_REQUEST { log local0. "BNCn11|rb-bare|[call p]|[call bnc_ra::p]"; HTTP::respond 200 content ok }',
        },
        [f"{C} {V}/a"],
        "BNCn11",
        pool=False,
    )
    # d: provider rule replaced between requests
    objs = [("ltm virtual", "/Common/bnc_vs"), ("ltm rule", RA), ("ltm rule", RB)]
    lab.require_absent(*objs)
    r = {
        "rules": {
            RA: "proc p {} { return v1 }",
            RB: 'when HTTP_REQUEST { log local0. "BNCn11|replaced|[call bnc_ra::p]"; HTTP::respond 200 content ok }',
        },
        "load": [],
        "traffic": [],
        "profiles": "tcp {} http {}",
    }
    try:
        mark = lab.log_mark()
        r["load"].append(
            dict(
                zip(
                    ("rc", "out"),
                    lab.load(
                        "ltm rule /Common/bnc_ra {\nproc p {} { return v1 }\n}\nltm rule /Common/bnc_rb {\n"
                        + r["rules"][RB]
                        + "\n}\n"
                    ),
                )
            )
        )
        r["load"].append(
            dict(
                zip(("rc", "out"), lab.load(lab.vs_conf([RB], pool=False))),
                what="virtual",
            )
        )
        t = lab.client(f"{C} {V}/1")
        r["traffic"].append(
            {"cmd": f"{C} {V}/1", "rc": t.returncode, "out": t.stdout, "err": t.stderr}
        )
        r["load"].append(
            dict(
                zip(
                    ("rc", "out"),
                    lab.load("ltm rule /Common/bnc_ra {\nproc p {} { return v2 }\n}\n"),
                ),
                what="replace provider",
            )
        )
        t = lab.client(f"{C} {V}/2")
        r["traffic"].append(
            {"cmd": f"{C} {V}/2", "rc": t.returncode, "out": t.stdout, "err": t.stderr}
        )
        r["load"].append(
            dict(
                zip(
                    ("rc", "out"),
                    lab.load("ltm rule /Common/bnc_ra {\nwhen RULE_INIT { }\n}\n"),
                ),
                what="provider without p",
            )
        )
        t = lab.client(f"{C} {V}/3")
        r["traffic"].append(
            {"cmd": f"{C} {V}/3", "rc": t.returncode, "out": t.stdout, "err": t.stderr}
        )
        dl = lab.bigip(
            "tmsh -q delete ltm rule /Common/bnc_ra 2>&1; echo rc=$?"
        ).stdout.strip()
        r["extra"] = [
            "APPLIANCE $ tmsh delete ltm rule /Common/bnc_ra (while bnc_rb calls it)\n"
            + dl
        ]
        t = lab.client(f"{C} {V}/4")
        r["traffic"].append(
            {"cmd": f"{C} {V}/4", "rc": t.returncode, "out": t.stdout, "err": t.stderr}
        )
        time.sleep(2)
        r["log"] = lab.tmm_lines(lab.log_since(mark, "BNCn11"), "BNCn11")
        r["errors"] = lab.log_since(mark, "TCL error")
    finally:
        r["cleanup"] = lab.delete(*objs)
    r["script"] = (
        "ltm rule /Common/bnc_ra {\nproc p {} { return v1 }\n}\nltm rule /Common/bnc_rb {\n"
        + r["rules"][RB]
        + "\n}\n"
        "ltm rule /Common/bnc_ra {\nproc p {} { return v2 }\n}\nltm rule /Common/bnc_ra {\nwhen RULE_INIT { }\n}\n"
    )
    out["provider-lifetime"] = r
    return out


def n13_storage():
    rules = {
        RA: "when RULE_INIT { set static::bnq13 from-ra-init }",
        RB: "proc rd {} { return [list [info exists static::bnq13] [expr {[info exists static::bnq13] ? $static::bnq13 : {}}] [info exists static::bnq13cnt]] }\n"
        "when HTTP_REQUEST {\n"
        '  log local0. "BNCn13|tmm[TMM::cmp_unit]|event=$static::bnq13|proc=[call rd]|cnt=[expr {[info exists static::bnq13cnt] ? $static::bnq13cnt : 0}]|local=[info exists bnq13local]"\n'
        "  if {![info exists static::bnq13cnt]} { set static::bnq13cnt 0 }; incr static::bnq13cnt; set bnq13local 1; HTTP::respond 200 content ok\n}",
    }
    return {
        "run": lab.run_case(
            rules,
            [f"for i in $(seq 1 12); do curl -s -m3 -o /dev/null {V}/c$i; done"],
            "BNCn13",
            pool=False,
        )
    }


def q17_persist():
    out = {}
    for name, prof in (
        ("plain", "tcp {} http {}"),
        ("oneconnect", "tcp {} http {} oneconnect {}"),
    ):
        rules = {
            RA: 'when HTTP_REQUEST { if {[HTTP::uri] eq "/one"} { persist uie bnqk17 60 } ; log local0. "BNC17u|req|[HTTP::uri]|[persist lookup uie bnqk17]" }\n'
            'when HTTP_REQUEST_SEND { log local0. "BNC17u|send|[clientside {HTTP::uri}]|[LB::server]" }\n'
            'when LB_SELECTED { log local0. "BNC17u|lb|[LB::server]" }'
        }
        r = lab.run_case(
            rules,
            [f"{C} {V}/one {V}/two"],
            "BNC17u",
            profiles=prof,
            vs_extra=" persist { universal { default yes } }\n",
            extra_list=[],
        )
        r["extra"] = [
            "APPLIANCE $ tmsh show ltm persistence persist-records (after cleanup)\n"
            + lab.bigip(
                "tmsh -q show ltm persistence persist-records 2>&1 | head -12"
            ).stdout.rstrip()
        ]
        out[name] = r
    return out


def object_path_runtime():
    lab.ensure_backend()
    lab.ensure_backend(19914)
    objs = [
        ("ltm virtual", "/TenantA/bnc_vs"),
        ("ltm rule", "/TenantA/bnc_rp"),
        ("ltm rule", "/Common/bnc_rp"),
        ("ltm pool", "/TenantA/web_c"),
        ("ltm pool", "/Common/web_c"),
        ("ltm pool", "/TenantB/web_b"),
        ("ltm pool", "/Common/web_only_common"),
        ("ltm node", "/TenantA/192.168.9.80"),
        ("ltm node", "/TenantB/192.168.9.80"),
        ("auth partition", "TenantA"),
        ("auth partition", "TenantB"),
    ]
    lab.require_absent(*[o for o in objs if o[0] != "ltm node"])
    body = (
        "when HTTP_REQUEST {\n  switch -- [HTTP::uri] {\n    /c { set c [catch {pool web_c} r] }\n    /b { set c [catch {pool web_b} r] }\n"
        "    /oc { set c [catch {pool web_only_common} r] }\n    /cc { set c [catch {pool /Common/web_c} r] }\n"
        "    /x { set c [catch {pool bnq_no_such_pool} r] }\n    default { set c - ; set r default }\n  }\n"
        '  log local0. "BNCop|RULE|[HTTP::uri]|$c|$r"\n}\n'
        'when HTTP_REQUEST_SEND { log local0. "BNCop|RULE|send|[clientside {HTTP::uri}]|[LB::server pool]|[LB::server addr]:[LB::server port]" }'
    )
    res = {"extra": [], "traffic": [], "load": [], "log": []}
    setup = [
        "tmsh -q create auth partition TenantA",
        "tmsh -q create auth partition TenantB",
        "tmsh -q create ltm pool /TenantA/web_c members add { 192.168.9.80:19913 } monitor none",
        "tmsh -q create ltm pool /Common/web_c members add { 192.168.9.80:19914 } monitor none",
        "tmsh -q create ltm pool /Common/web_only_common members add { 192.168.9.80:19914 } monitor none",
        "tmsh -q create ltm pool /TenantB/web_b members add { 192.168.9.80:19914 } monitor none",
    ]
    try:
        for c in setup:
            res["extra"].append(
                f"SETUP $ {c}\n" + lab.bigip(c + " 2>&1; echo rc=$?").stdout.rstrip()
            )
        import re as _re

        arms = {
            "/c": "web_c",
            "/b": "web_b",
            "/oc": "web_only_common",
            "/cc": "/Common/web_c",
            "/x": "bnq_no_such_pool",
        }
        for rule in ("/TenantA/bnc_rp", "/Common/bnc_rp"):
            live = dict(arms)
            while True:
                sw = "".join(
                    f"    {u} {{ set c [catch {{pool {p}}} r] }}\n"
                    for u, p in live.items()
                )
                b = (
                    "when HTTP_REQUEST {\n  switch -- [HTTP::uri] {\n"
                    + sw
                    + "    default { set c - ; set r default }\n  }\n"
                    f'  log local0. "BNCop|{rule}|[HTTP::uri]|$c|$r"\n}}\n'
                    f'when HTTP_REQUEST_SEND {{ log local0. "BNCop|{rule}|send|[clientside {{HTTP::uri}}]|[LB::server pool]|[LB::server addr]:[LB::server port]" }}'
                )
                rc, o = lab.load(f"ltm rule {rule} {{\n{b}\n}}\n")
                res["load"].append(
                    {"rc": rc, "out": o, "what": rule + " arms " + " ".join(live)}
                )
                vs = (
                    f"ltm virtual /TenantA/bnc_vs {{\n destination /TenantA/192.168.9.24:19912\n mask 255.255.255.255\n ip-protocol tcp\n"
                    f" profiles {{ /Common/tcp {{}} /Common/http {{}} }}\n pool /TenantA/web_c\n source-address-translation {{ type automap }}\n rules {{ {rule} }}\n}}\n"
                )
                rc2, o2 = lab.load(vs)
                res["load"].append(
                    {
                        "rc": rc2,
                        "out": o2,
                        "what": "virtual /TenantA/bnc_vs with " + rule,
                    }
                )
                if rc2 == 0:
                    break
                m = _re.search(r"Unable to find pool \((.*?)\)", o2)
                gone = [u for u, p in live.items() if m and p == m.group(1)]
                if not gone:
                    break
                del live[gone[0]]
            res.setdefault("bodies", {})[rule] = b
            mark = lab.log_mark()
            if rc2 == 0:
                for u in list(live) + ["/d"]:
                    t = lab.client(f"{C} {V}{u}")
                    res["traffic"].append(
                        {
                            "cmd": f"{C} {V}{u}  [{rule}]",
                            "rc": t.returncode,
                            "out": t.stdout,
                            "err": t.stderr,
                        }
                    )
            time.sleep(2)
            res["log"] += lab.tmm_lines(lab.log_since(mark, "BNCop"), "BNCop")
            res.setdefault("errors", []).extend(lab.log_since(mark, "TCL error"))
            lab.delete(("ltm virtual", "/TenantA/bnc_vs"), ("ltm rule", rule))
            lab.bigip(
                "tmsh -q delete ltm virtual-address /TenantA/192.168.9.24 2>/dev/null"
            )
    finally:
        lab.bigip(
            "tmsh -q delete ltm virtual-address /TenantA/192.168.9.24 2>/dev/null"
        )
        res["cleanup"] = lab.delete(*objs)
    res["script"] = "".join(
        f"ltm rule {k} {{\n{v}\n}}\n" for k, v in res.get("bodies", {}).items()
    )
    res["setup"] = setup
    return res


def q13_server_closed_oneconnect():
    prof = "ltm profile tcp /Common/bnc_tcp5 {\n defaults-from /Common/tcp\n idle-timeout 5\n}\n"
    rule = {
        RA: 'when CLIENT_ACCEPTED { log local0. "BNC13s|client-accepted|[clock seconds]" }\n'
        'when SERVER_CONNECTED { log local0. "BNC13s|server-connected|[clock seconds]" }\n'
        'when CLIENT_CLOSED { log local0. "BNC13s|client-closed|[clock seconds]" }\n'
        'when SERVER_CLOSED { log local0. "BNC13s|server-closed|[clock seconds]" }'
    }
    return {
        "run": lab.run_case(
            rule,
            [f"{C} {V}/one {V}/two"],
            "BNC13s",
            profiles="tcp { context clientside } bnc_tcp5 { context serverside } http {} oneconnect {}",
            extra_conf=prof,
            extra_objects=(("ltm profile tcp", "/Common/bnc_tcp5"),),
            wait=20,
        )
    }


STOCK = (
    "after append array binary break case catch cd clock close concat continue dict encoding eof error eval exec exit "
    "expr fblocked fconfigure fcopy file fileevent flush for foreach format gets glob global history if incr info interp "
    "join lappend lassign lindex linsert list llength load lrange lrepeat lreplace lsearch lset lsort namespace open "
    "package pid proc puts pwd read regexp regsub rename return scan seek set socket source split string subst switch "
    "tell time trace unknown unset update uplevel upvar variable vwait while apply chan coroutine"
)


def n01_literal_acceptance():
    cmds = STOCK.split()
    script = (
        "cd /var/tmp && mkdir -p bnc_n01 && cd bnc_n01\n"
        "tmsh -q list ltm rule /Common/bnc_rn01 >/dev/null 2>&1 && { echo NAME-IN-USE; exit 2; }\n"
        "for c in " + " ".join(cmds) + "; do\n"
        " printf 'ltm rule /Common/bnc_rn01 {\\nwhen RULE_INIT { if {0} { %s } }\\n}\\n' \"$c\" > r.conf\n"
        " out=$(tmsh -q load sys config merge file r.conf verify 2>&1); rc=$?\n"
        " echo \"$c|$rc|$(echo \"$out\" | grep -v -e '^Validating' -e 'r.conf$' -e '^$' -e 'Unexpected Error' | tr '\\n' ' ')\"\n"
        "done\ncd /var/tmp && rm -rf bnc_n01\n"
    )
    lit = lab.bigip("bash -s", stdin=script, timeout=1200).stdout
    probe = lab.probe_body(
        [
            (
                "exists",
                "set out {}; foreach c {"
                + STOCK
                + "} { lappend out $c [llength [info commands ::$c]] }; set out",
            )
        ]
    )
    rt = lab.run_tmm_ri(probe)
    return {
        "literal": lit,
        "runtime": rt,
        "script": script,
        "absent": not lab.exists("ltm rule", "/Common/bnc_rn01"),
    }


FLOWS = dict(
    ts06=ts06_snatpool,
    n11=n11_cross_rule_call,
    n13=n13_storage,
    q17=q17_persist,
    op=object_path_runtime,
    q13=q13_server_closed_oneconnect,
    n01=n01_literal_acceptance,
)

if __name__ == "__main__":
    for n in sys.argv[1:] or list(FLOWS):
        r = FLOWS[n]()
        if n == "n01":
            (RUNS / "gap-n01.json").write_text(json.dumps(r, indent=1))
            print("== n01")
            print(r["literal"])
            print("\n".join(r["runtime"].get("log", [])[:6]))
            print("absent", r["absent"])
        elif n in ("ts06", "op"):
            save(n, r)
        else:
            for k, v in r.items():
                save(f"{n}-{k}", v)
