#!/usr/bin/env python3
# tcl-lsp — Copyright (C) 2026 James Deucker (bitwisecook) — SPDX: AGPL-3.0-or-later
"""ASM getters suspend when run via `eval`; invoked directly they return values. Re-run each affected ASM case with the
call text inlined in the ASM_REQUEST_DONE handler (ASM enabled via the owner's compiled policy, read-only). A call that
is load-valid executes; a bad-argument variant is rejected at load and that verdict is recorded."""

import json
import sys
import time

import lab

P = "/Common/__tcl_lsp_evtflow_egh_asm_blocking"
MERGED = "/tmp/claude-501/bq/runs/argspec-merged.json"
NS = ("ASM", "BOTDEFENSE", "ANTIFRAUD", "DOSL7", "PSM")
with open(MERGED) as _json_stream:
    b = json.load(_json_stream)
cases = b["cases"]


def affected(c):
    rm = c.get("runtime_module") or {}
    return "Suspending" in rm.get("result", "") or "incorrect context" in rm.get(
        "result", ""
    )


idx = [
    i
    for i, c in enumerate(cases)
    if any(c["command"] == n or c["command"].startswith(n + "::") for n in NS)
    and affected(c)
]
print(f"{len(idx)} affected ASM cases to inline", file=sys.stderr)
lab.ensure_backend()
lab.load(lab.POOL_CONF)
try:
    for n, i in enumerate(idx):
        call = cases[i]["call"]
        rule = (
            f"when HTTP_REQUEST {{ ASM::enable {P} }}\n"
            f'when ASM_REQUEST_DONE {{ set rc [catch {{ {call} }} r]; regsub -all {{[\\r\\n|]+}} $r {{ / }} r; log local0. "BNCai|{i}|$rc|[string range $r 0 160]|end" }}'
        )
        lab.require_absent(
            ("ltm virtual", "/Common/bnc_vs"), ("ltm rule", "/Common/bnc_asmr")
        )
        rc, out = lab.load(f"ltm rule /Common/bnc_asmr {{\n{rule}\n}}\n")
        if rc != 0:
            msg = " ".join(l for l in out.splitlines() if "error" in l.lower())[:140]
            cases[i]["runtime_module"] = {
                "rc": None,
                "result": f"rejected at load in ASM_REQUEST_DONE: {msg}",
                "event": "ASM_REQUEST_DONE",
                "module": "asm-inline",
            }
        else:
            lab.load(
                "ltm virtual /Common/bnc_vs {\n destination 192.168.9.24:19912\n mask 255.255.255.255\n ip-protocol tcp\n profiles { tcp {} http {} websecurity {} }\n pool /Common/bnc_pool\n source-address-translation { type automap }\n rules { /Common/bnc_asmr }\n}\n"
            )
            time.sleep(1)
            lab.client("curl -sS -m8 -o /dev/null 'http://192.168.9.24:19912/a?q=1'")
            time.sleep(3)
            res = None
            for l in lab.bigip(
                "grep -h 'BNCai|' /var/log/ltm | tail -40"
            ).stdout.splitlines():
                l = l[l.find("BNCai|") :]
                p = l.split("|")
                if len(p) >= 4 and p[-1] == "end" and p[1] == str(i):
                    res = {
                        "rc": int(p[2]),
                        "result": "|".join(p[3:-1]),
                        "event": "ASM_REQUEST_DONE",
                        "module": "asm-inline",
                    }
            cases[i]["runtime_module"] = res or {
                "rc": None,
                "result": "no result inline (suspends/parks the event)",
                "event": "ASM_REQUEST_DONE",
                "module": "asm-inline",
            }
            lab.delete(("ltm virtual", "/Common/bnc_vs"))
        lab.delete(("ltm rule", "/Common/bnc_asmr"))
        if n % 20 == 0:
            with open(MERGED, "w") as _json_stream:
                json.dump(b, _json_stream)
            print(f"{n}/{len(idx)}", file=sys.stderr, flush=True)
finally:
    lab.delete(
        ("ltm virtual", "/Common/bnc_vs"),
        ("ltm rule", "/Common/bnc_asmr"),
        ("ltm pool", "/Common/bnc_pool"),
    )
    with open(MERGED, "w") as _json_stream:
        json.dump(b, _json_stream)
print("done", file=sys.stderr)
