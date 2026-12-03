#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Argument processing of the GTM rule commands (`gtm rule` objects), at load time and at run time.

GTM rules are checked by a separate checker table (37 commands: pool, members, persist, path, qos_score, LB::status, …)
whose object arguments must name existing GTM objects. This script creates a minimal GTM configuration (datacenter,
generic-host server with one virtual server, pool, wide IP, DNS listener), then for each case:
  loader:  `gtm rule /Common/bnc_gr { when DNS_REQUEST { if {0} { CALL } } }` merged with `verify`;
  runtime: the call run through `eval` in DNS_REQUEST of a rule attached to the wide IP, triggered by a DNS query.
Needs GTM provisioned. Everything it creates is deleted at the end.

Usage: argspec_gtm.py > out.json
"""

from __future__ import annotations

import io
import json
import re
import subprocess
import sys
import tarfile
import time

import lab

V = "192.168.9.24"
P = "/Common/bnc_gpool"
WIP = "bnc.example"

SETUP = f"""gtm datacenter /Common/bnc_dc {{ }}
gtm server /Common/bnc_gs {{
    datacenter /Common/bnc_dc
    addresses {{ 10.99.0.1 {{ device-name bnc_gs }} }}
    product generic-host
    monitor none
    virtual-servers {{ bnc_gvs {{ destination 10.99.0.10:80 }} }}
}}
gtm pool a {P} {{
    members {{ /Common/bnc_gs:bnc_gvs {{ member-order 0 }} }}
    monitor none
}}
gtm wideip a /Common/{WIP} {{
    pools {{ {P} {{ order 0 }} }}
}}
"""
LISTENER = f"""ltm virtual /Common/bnc_gdns {{
    destination {V}:19953
    ip-protocol udp
    mask 255.255.255.255
    profiles {{ /Common/dns {{ }} /Common/udp_gtm_dns {{ }} }}
}}
"""
OBJECTS = [
    ("ltm virtual", "/Common/bnc_gdns"),
    ("gtm wideip a", f"/Common/{WIP}"),
    ("gtm pool a", P),
    ("gtm server", "/Common/bnc_gs"),
    ("gtm datacenter", "/Common/bnc_dc"),
]

# (command, argument variants). Values name the objects created above.
CASES = {
    "active_members": [
        "",
        P,
        f"-list {P}",
        f"a {P}",
        f"-list a {P}",
        "/Common/bnc_none",
        f"{P} extra",
    ],
    "client_port": ["", "x"],
    "cname": ["", "c.example", "c.example 30", "c.example x", "c.example 30 extra"],
    "findstr": ["", "abc b", "abc b 1", "abc b 1 c", "abc b x", "abc b 1 c extra"],
    "forward": ["", "x"],
    "host": ["", "10.1.2.3", "10.1.2.3:53", "not-an-ip", "10.1.2.3 53"],
    "matchregion": [
        "",
        "ldns /Common/bnc_none",
        "10.1.2.3 /Common/bnc_none",
        "-item ldns x",
    ],
    "members": [
        "",
        P,
        f"-list {P}",
        f"{P} green",
        f"{P} purple",
        f"a {P}",
        f"{P} green extra",
    ],
    "nodes_up": [
        "",
        "/Common/bnc_gs:bnc_gvs",
        "/Common/bnc_gs bnc_gvs",
        "/Common/bnc_none",
    ],
    "noerror": ["", "x"],
    "path": [
        "",
        f"pool {P} rtt",
        "vs /Common/bnc_gs:bnc_gvs hops",
        "link x rtt",
        "bogus x rtt",
        f"-noadd pool {P} rtt",
    ],
    "persist": [
        "",
        "enable",
        "disable",
        "none",
        "uie k",
        "prefix 24",
        "application enable",
        "application uie k",
        "bogus",
        "enable extra extra extra",
    ],
    "pool": ["", P, f"{P} member /Common/bnc_gs:bnc_gvs", f"a {P}", "/Common/bnc_none"],
    "pools": ["", "-list", "green", "-list green", "purple", "a"],
    "qos_weight": ["", "rtt 10", "x"],
    "qos_score": ["", "-aslong", "-integer", "x"],
    "rcode": ["", "NXDOMAIN", "3", "3 1", "3 x", "3 1 extra"],
    "substr": ["", "abcd 1", "abcd 1 b", "abcd x", "abcd 1 b extra"],
    "ttl": ["", "30", "x", "30 extra"],
    "uptime": ["", "x"],
    "whereami": ["", "x"],
    "whoami": ["", "x"],
    "wideip": ["", "name", "type", "query_level", "bogus", "name extra"],
    "DNS::rrname": ["", "x"],
    "DNS::rrtype": ["", "x"],
    "IP::addr": [
        "",
        "10.1.2.3 equals 10.1.2.0/24",
        "[IP::client_addr] equals 10.0.0.0/8",
        "10.1.2.3 mask 255.0.0.0",
        "x equals y",
    ],
    "IP::client_addr": ["", "x"],
    "IP::local_addr": ["", "x"],
    "IP::protocol": ["", "x"],
    "IP::remote_addr": ["", "x"],
    "IP::server_addr": ["", "x"],
    "LB::server": ["", "addr", "name", "pool", "port", "bogus", "addr extra"],
    "LB::status": [
        "",
        "up",
        f"pool {P} up",
        "vs /Common/bnc_gs:bnc_gvs up",
        "bogus",
        f"pool {P} bogus",
    ],
    "LINK::vlan_id": ["", "x"],
    "TCP::client_port": ["", "x"],
    "TCP::server_port": ["", "x"],
    "UDP::client_port": ["", "x"],
    "UDP::server_port": ["", "x"],
}


def calls():
    return [(c, a, f"{c} {a}".strip()) for c, vs in CASES.items() for a in vs]


def loader(items):
    files, lines = {}, []
    for i, (_c, _a, call) in enumerate(items):
        files[f"j{i}.conf"] = (
            f"gtm rule /Common/bnc_gr {{\n    when DNS_REQUEST {{\n  if {{0}} {{\n    {call}\n  }}\n}}\n}}\n"
        )
        lines.append(
            f'run util bash -c "echo ===J {i}"\nload sys config merge file /var/tmp/bnc_gr/j{i}.conf verify'
        )
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as t:
        for name, txt in list(files.items()) + [
            ("batch.tmsh", "\n".join(lines) + "\n")
        ]:
            d = txt.encode()
            ti = tarfile.TarInfo(name)
            ti.size, ti.mtime = len(d), 1700000000
            t.addfile(ti, io.BytesIO(d))
    subprocess.run(
        [
            *lab.SSH,
            lab.BIGIP,
            "rm -rf /var/tmp/bnc_gr && mkdir -p /var/tmp/bnc_gr && tar -C /var/tmp/bnc_gr -xf -",
        ],
        input=buf.getvalue(),
        check=True,
    )
    r = lab.bigip(
        "cd /var/tmp/bnc_gr && tmsh -q < batch.tmsh 2>&1; rm -rf /var/tmp/bnc_gr",
        timeout=3600,
    ).stdout
    parts = re.split(r"^===J (\d+)$", r, flags=re.MULTILINE)
    out = {}
    for k in range(1, len(parts) - 1, 2):
        m = parts[k + 1]
        msgs = [
            l.strip()
            for l in m.splitlines()
            if re.search(r"error|warning|Error", l) and "Validating" not in l
        ]
        out[int(parts[k])] = {
            "verdict": "error"
            if "Unexpected Error" in m or "Error" in m
            else ("warning" if msgs else "ok"),
            "messages": msgs[:4],
        }
    return out


def runtime(items):
    body = ["when DNS_REQUEST {"]
    for i, (_c, _a, call) in enumerate(items):
        body.append(
            f"  set bq_c {{{call}}}; set bq_rc [catch {{eval $bq_c}} bq_r]; regsub -all {{[\\r\\n]+}} $bq_r {{ / }} bq_r"
        )
        body.append(f'  log local0. "BNCgs|{i}|$bq_rc|[string range $bq_r 0 300]|end"')
    body.append("}")
    rule = "\n".join(body)
    conf = f"gtm rule /Common/bnc_gr {{\n{rule}\n}}\n"
    rc, out = lab.load(conf)
    res = {"load": [rc, out[-500:]]}
    if rc == 0:
        lab.load(
            f"gtm wideip a /Common/{WIP} {{\n    pools {{ {P} {{ order 0 }} }}\n    rules {{ /Common/bnc_gr }}\n}}\n"
        )
        time.sleep(3)
        res["dig"] = lab.client(
            f"dig +time=2 +tries=1 @{V} -p 19953 {WIP} A | grep -E 'status|^{WIP}' || true"
        ).stdout
        time.sleep(4)
        # GTM rules may log to /var/log/gtm or /var/log/ltm; BNCgs| lines are unique to this run's rule
        lines = sorted(
            set(
                lab.bigip(
                    "grep -h 'BNCgs|' /var/log/gtm /var/log/ltm 2>/dev/null | tail -3000"
                ).stdout.splitlines()
            )
        )
        res["lines"] = lines
        lab.load(
            f"gtm wideip a /Common/{WIP} {{\n    pools {{ {P} {{ order 0 }} }}\n    rules none\n}}\n"
        )
    lab.delete(("gtm rule", "/Common/bnc_gr"))
    per = {}
    for l in res.get("lines", []):
        l = l[l.find("BNCgs|") :]
        p = l.split("|")
        if len(p) >= 4 and p[-1] == "end":
            per[int(p[1])] = {"rc": int(p[2]), "result": "|".join(p[3:-1])}
    return per, res


def main() -> int:
    lab.require_absent(*OBJECTS, ("gtm rule", "/Common/bnc_gr"))
    items = calls()
    try:
        rc, out = lab.load(SETUP)
        assert rc == 0, out
        rc, out = lab.load(LISTENER)
        assert rc == 0, out
        ld = loader(items)
        rt, raw = runtime(items)
    finally:
        cleanup = lab.delete(("gtm rule", "/Common/bnc_gr"), *OBJECTS)
    cases = [
        {
            "command": c,
            "args": a,
            "call": call,
            "loader": ld.get(i),
            "runtime": rt.get(i),
        }
        for i, (c, a, call) in enumerate(items)
    ]
    json.dump(
        {"cases": cases, "runtime_raw": raw, "cleanup": cleanup}, sys.stdout, indent=1
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
