# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""object-path-resolution rows: nested folders, data groups, snatpools, absolute paths, tmsh property references."""

from __future__ import annotations

import json
import os
import time
from pathlib import Path

import lab

RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
V = "http://192.168.9.24:19912"
C = "curl -sS -m5 -w ' HTTP=%{http_code}\\n'"


def sh(out, c, label="SETUP"):
    out.append(f"{label} $ {c}\n" + lab.bigip(c + " 2>&1; echo rc=$?").stdout.rstrip())


def main():
    lab.ensure_backend()
    lab.ensure_backend(19914)
    out, traffic, logs, loads = [], [], [], []
    m13, m14 = "192.168.9.80:19913", "192.168.9.80:19914"
    objs = [
        ("ltm virtual", "/TenantA/sub/bnc_vs"),
        ("ltm rule", "/TenantA/sub/bnc_rpath"),
        ("ltm pool", "/TenantA/sub/w_here"),
        ("ltm pool", "/TenantA/w_parent"),
        ("ltm pool", "/Common/w_parent"),
        ("ltm pool", "/Common/w_common"),
        ("ltm pool", "/TenantA/w_suffix"),
        ("ltm data-group internal", "/TenantA/sub/dg_here"),
        ("ltm data-group internal", "/Common/dg_here"),
        ("ltm data-group internal", "/TenantA/dg_parent"),
        ("ltm data-group internal", "/Common/dg_common"),
        ("ltm snatpool", "/Common/sp_common"),
        ("ltm snat-translation", "/Common/192.0.2.40"),
        ("ltm pool", "/TenantA/sub/w_mon"),
        ("ltm monitor http", "/TenantA/bnc_mon"),
        ("ltm monitor http", "/Common/bnc_mon"),
        ("ltm profile http", "/TenantA/bnc_http"),
        ("ltm profile http", "/Common/bnc_http"),
        ("ltm node", "/TenantA/sub/192.168.9.80"),
        ("ltm node", "/TenantA/192.168.9.80"),
        ("ltm virtual-address", "/TenantA/sub/192.168.9.24"),
        ("sys folder", "/TenantA/sub"),
        ("auth partition", "TenantA"),
    ]
    lab.require_absent(
        *[
            o
            for o in objs
            if o[0] not in ("ltm node", "ltm snat-translation", "ltm virtual-address")
        ]
    )
    try:
        for c in (
            "tmsh -q create auth partition TenantA",
            "tmsh -q create sys folder /TenantA/sub",
            f"tmsh -q create ltm pool /TenantA/sub/w_here members add {{ {m13} }}",
            f"tmsh -q create ltm pool /TenantA/w_parent members add {{ {m13} }}",
            f"tmsh -q create ltm pool /Common/w_parent members add {{ {m14} }}",
            f"tmsh -q create ltm pool /Common/w_common members add {{ {m14} }}",
            f"tmsh -q create ltm pool /TenantA/w_suffix members add {{ {m13} }}",
            "tmsh -q create ltm data-group internal /TenantA/sub/dg_here type string records add { k { data sub } }",
            "tmsh -q create ltm data-group internal /Common/dg_here type string records add { k { data common } }",
            "tmsh -q create ltm data-group internal /TenantA/dg_parent type string records add { k { data tenant } }",
            "tmsh -q create ltm data-group internal /Common/dg_common type string records add { k { data common-only } }",
            "tmsh -q create ltm snatpool /Common/sp_common members add { 192.0.2.40 }",
        ):
            sh(out, c)
        arms = {
            "/here": "pool w_here",
            "/parent": "pool w_parent",
            "/common": "pool w_common",
            "/suffix": "pool /TenantB/w_suffix",
            "/abs": "pool /TenantA/w_parent",
            "/dg": 'log local0. "BNCpa|dg|[class lookup k dg_here]|[class lookup k dg_parent]|[class lookup k dg_common]"',
            "/dgabs": 'log local0. "BNCpa|dgabs|[class lookup k /Common/dg_here]"',
            "/snat": "snatpool sp_common",
        }
        live = dict(arms)
        import re

        while True:
            sw = "".join(f"    {u} {{ {a} }}\n" for u, a in live.items())
            body = (
                "when HTTP_REQUEST {\n  switch -- [HTTP::uri] {\n" + sw + "  }\n}\n"
                'when HTTP_REQUEST_SEND { log local0. "BNCpa|send|[clientside {HTTP::uri}]|[LB::server pool]|[LB::server port]" }'
            )
            rc, o = lab.load(f"ltm rule /TenantA/sub/bnc_rpath {{\n{body}\n}}\n")
            loads.append({"rc": rc, "out": o, "what": "rule arms " + " ".join(live)})
            if rc != 0:
                m = re.search(r"Unable to find \w+ \((.*?)\)", o)
                gone = [u for u, a in live.items() if m and m.group(1) in a]
                if not gone:
                    break
                del live[gone[0]]
                continue
            vs = (
                "ltm virtual /TenantA/sub/bnc_vs {\n destination /TenantA/sub/192.168.9.24:19912\n mask 255.255.255.255\n ip-protocol tcp\n"
                " profiles { /Common/tcp {} /Common/http {} }\n pool /TenantA/sub/w_here\n source-address-translation { type automap }\n"
                " rules { /TenantA/sub/bnc_rpath }\n}\n"
            )
            rc2, o2 = lab.load(vs)
            loads.append({"rc": rc2, "out": o2, "what": "virtual /TenantA/sub/bnc_vs"})
            if rc2 == 0:
                break
            m = re.search(r"Unable to find [\w -]*?\((.*?)\)", o2, re.IGNORECASE)
            gone = [u for u, a in live.items() if m and m.group(1) in a]
            if not gone:
                break
            del live[gone[0]]
        mark = lab.log_mark()
        if rc2 == 0:
            for u in list(live) + ["/default"]:
                t = lab.client(f"{C} {V}{u}")
                traffic.append(
                    {
                        "cmd": f"{C} {V}{u}",
                        "rc": t.returncode,
                        "out": t.stdout,
                        "err": t.stderr,
                    }
                )
        time.sleep(2)
        logs = lab.tmm_lines(lab.log_since(mark, "BNCpa"), "BNCpa")
        errors = lab.log_since(mark, "TCL error")
        lab.delete(
            ("ltm virtual", "/TenantA/sub/bnc_vs"),
            ("ltm rule", "/TenantA/sub/bnc_rpath"),
        )
        # tmsh property references: pool monitor and virtual profile, relative names from /TenantA/sub
        for c in (
            'tmsh -q create ltm monitor http /TenantA/bnc_mon send "GET /tenant"',
            'tmsh -q create ltm monitor http /Common/bnc_mon send "GET /common"',
            f"tmsh -q create ltm pool /TenantA/sub/w_mon members add {{ {m13} }} monitor bnc_mon",
            "tmsh -q list ltm pool /TenantA/sub/w_mon monitor",
            "tmsh -q create ltm profile http /TenantA/bnc_http defaults-from /Common/http description tenant",
            "tmsh -q create ltm profile http /Common/bnc_http defaults-from /Common/http description common",
            "tmsh -q create ltm virtual /TenantA/sub/bnc_vs destination /TenantA/sub/192.168.9.24:19912 ip-protocol tcp profiles add { /Common/tcp bnc_http }",
            "tmsh -q list ltm virtual /TenantA/sub/bnc_vs profiles",
            "tmsh -q delete ltm virtual /TenantA/sub/bnc_vs",
            "tmsh -q delete ltm profile http /TenantA/bnc_http",
            "tmsh -q create ltm virtual /TenantA/sub/bnc_vs destination /TenantA/sub/192.168.9.24:19912 ip-protocol tcp profiles add { /Common/tcp bnc_http }",
            "tmsh -q list ltm virtual /TenantA/sub/bnc_vs profiles",
        ):
            sh(out, c, "APPLIANCE")
    finally:
        lab.bigip(
            "tmsh -q delete ltm virtual /TenantA/sub/bnc_vs 2>/dev/null; tmsh -q delete ltm virtual-address /TenantA/sub/192.168.9.24 2>/dev/null"
        )
        cl = lab.delete(*objs)
    r = {
        "script": f"ltm rule /TenantA/sub/bnc_rpath {{\n{body}\n}}\n",
        "load": loads,
        "traffic": traffic,
        "log": logs,
        "errors": errors,
        "extra": out,
        "cleanup": cl,
    }
    (RUNS / "paths.json").write_text(json.dumps(r, indent=1))
    for ld in loads:
        if ld["rc"]:
            print("LOAD", ld["what"], ld["out"][-250:])
    for t in traffic:
        print("T", t["cmd"][-12:], (t["out"] + t["err"]).strip()[:90])
    for l in logs + errors + out[-12:] + cl:
        print(" ", l[:300])


main()
