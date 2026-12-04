#!/usr/bin/env python3
# tcl-lsp — Copyright (C) 2026 James Deucker (bitwisecook) — SPDX: AGPL-3.0-or-later
"""Run each ASM-family case one per rule in ASM_REQUEST_DONE (ASM enabled via the owner's already-compiled policy,
referenced read-only with ASM::enable), so a suspending command in one case cannot corrupt another. Checkpoints."""

import json
import sys

import lab

P = "/Common/__tcl_lsp_evtflow_egh_asm_blocking"
MERGED = "/tmp/claude-501/bq/runs/argspec-merged.json"
NS = ("ASM", "BOTDEFENSE", "ANTIFRAUD", "DOSL7", "PSM")
with open(MERGED) as _json_stream:
    b = json.load(_json_stream)
cases = b["cases"]
idx = [
    i
    for i, c in enumerate(cases)
    if any(c["command"] == n or c["command"].startswith(n + "::") for n in NS)
]


# re-do the ones currently showing the batching artefact or no real result
def needs(c):
    rm = c.get("runtime_module") or {}
    return rm.get("module") != "asm-single" and (
        "Suspending command" in rm.get("result", "")
        or "incorrect context" in rm.get("result", "")
        or rm.get("rc") is None
        or rm.get("module") == "asm-done"
    )


idx = [i for i in idx if needs(cases[i])]
print(f"{len(idx)} ASM cases to redo singly", file=sys.stderr)
lab.ensure_backend()
lab.load(lab.POOL_CONF)
try:
    for n, i in enumerate(idx):
        rule = (
            f"when HTTP_REQUEST {{ ASM::enable {P} }}\n"
            f'when ASM_REQUEST_DONE {{ set rc [catch {{{cases[i]["call"]}}} r]; regsub -all {{[\\r\\n|]+}} $r {{ / }} r; log local0. "BNCas1|{i}|$rc|[string range $r 0 160]|end" }}'
        )
        try:
            r = lab.run_case(
                {"/Common/bnc_asmr": rule},
                ["curl -sS -m8 -o /dev/null 'http://192.168.9.24:19912/a?q=1'"],
                "BNCas1",
                profiles="tcp {} http {} websecurity {}",
                pool=True,
                wait=3,
            )
        except SystemExit:
            lab.delete(
                ("ltm virtual", "/Common/bnc_vs"),
                ("ltm rule", "/Common/bnc_asmr"),
                ("ltm pool", "/Common/bnc_pool"),
            )
            lab.load(lab.POOL_CONF)
            continue
        res = None
        for l in r.get("log", []):
            l = l[l.find("BNCas1|") :]
            p = l.split("|")
            if len(p) >= 4 and p[-1] == "end" and p[1] == str(i):
                res = {
                    "rc": int(p[2]),
                    "result": "|".join(p[3:-1]),
                    "event": "ASM_REQUEST_DONE",
                    "module": "asm-single",
                }
        cases[i]["runtime_module"] = res or {
            "rc": None,
            "result": "no result in ASM_REQUEST_DONE (command may suspend/park or need another ASM event)",
            "event": "ASM_REQUEST_DONE",
            "module": "asm-single",
        }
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
