#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Run-time argument check of the ASM-family commands (ASM, BOTDEFENSE, ANTIFRAUD, DOSL7, PSM) against a live virtual
server that has an ASM policy bound, reusing the generated calls from a prior argspec run.

Unlike the generic pass (where these commands return `No pcb found` with no ASM on the virtual), here the commands
reach the ASM plugin. Setup, if absent: a RAPID_DEPLOYMENT ASM policy, an LTM policy `asm enable`, a virtual server
with the `websecurity` profile and that LTM policy, and a pool. Each case runs through `eval` in the event the grammar
allows (ASM_REQUEST_DONE / ASM_REQUEST_VIOLATION fall back to HTTP_REQUEST, where mutators run and getters report that
they need the request-done context). The virtual server is persistent across the sweep and torn down at the end unless
--keep.

Usage: argspec_asm.py LOADER_JSON --grammar G [--keep] > out.json
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import time

import lab

NS = ("ASM", "BOTDEFENSE", "ANTIFRAUD", "DOSL7", "PSM")
VS, POOL, ASMP, LTMP = (
    "/Common/bnc_vs",
    "/Common/bnc_pool",
    "/Common/bnc_asm",
    "/Common/bnc_asm_ltm",
)
# events these commands allow, in the order we try (only HTTP_REQUEST reliably fires with ASM bound)
EVENTS = ("HTTP_REQUEST",)
TRAFFIC = (
    "curl -sS -m8 -o /dev/null -w '%{http_code}\\n' 'http://192.168.9.24:19912/a?q=1'"
)


def ensure_setup():
    if (
        lab.bigip(
            f"tmsh -q list asm policy {ASMP} one-line 2>/dev/null | grep -c bnc_asm"
        ).stdout.strip()
        != "1"
    ):
        lab.bigip(
            f"tmsh create asm policy {ASMP} policy-template POLICY_TEMPLATE_RAPID_DEPLOYMENT encoding utf-8 2>&1"
        )
        for _ in range(25):
            if (
                lab.bigip(
                    f"tmsh -q list asm policy {ASMP} one-line 2>/dev/null | grep -c bnc_asm"
                ).stdout.strip()
                == "1"
            ):
                break
            time.sleep(3)
        lab.bigip(f"tmsh modify asm policy {ASMP} active 2>&1")
    if (
        lab.bigip(
            f"tmsh -q list ltm policy {LTMP} one-line 2>/dev/null | grep -c bnc_asm_ltm"
        ).stdout.strip()
        != "1"
    ):
        lab.load(
            f"ltm policy /Common/Drafts/bnc_asm_ltm {{\n controls {{ asm }}\n requires {{ http }}\n"
            f" rules {{ default {{ actions {{ 0 {{ asm enable policy {ASMP} }} }} }} }}\n strategy /Common/first-match\n}}\n"
        )
        lab.bigip("tmsh publish ltm policy /Common/Drafts/bnc_asm_ltm 2>&1")
    lab.ensure_backend()
    lab.load(lab.POOL_CONF)
    lab.load(
        f"ltm virtual {VS} {{\n destination 192.168.9.24:19912\n mask 255.255.255.255\n ip-protocol tcp\n"
        f" profiles {{ tcp {{}} http {{}} websecurity {{}} }}\n pool {POOL}\n source-address-translation {{ type automap }}\n"
        f" policies {{ {LTMP} {{}} }}\n}}\n"
    )
    time.sleep(3)  # let ASM apply the policy to the virtual


def event_for(grammar, cmd, form):
    cons = " ".join(grammar[cmd]["forms"][form]["constraints"])
    m = re.search(r"jet_checkEvent \{\{allow ([^}]*)\}", cons)
    allowed = m.group(1).split() if m else []
    return (
        "HTTP_REQUEST"
        if (not allowed or "ALL" in allowed or "HTTP_REQUEST" in allowed)
        else allowed[0]
    )


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("loader_json")
    ap.add_argument("--grammar", required=True)
    ap.add_argument("--keep", action="store_true")
    ap.add_argument("--chunk", type=int, default=10)
    a = ap.parse_args()
    with open(a.grammar) as _json_stream:
        grammar = json.load(_json_stream)["commands"]
    with open(a.loader_json) as _json_stream:
        d = json.load(_json_stream)
    cases = d["cases"]
    mine = [
        i
        for i, c in enumerate(cases)
        if any(c["command"] == n or c["command"].startswith(n + "::") for n in NS)
    ]
    ensure_setup()
    try:
        for ev in EVENTS:
            idx = [
                i
                for i in mine
                if event_for(grammar, cases[i]["command"], cases[i]["form"])
                in (ev, "HTTP_REQUEST")
            ]
            for k in range(0, len(idx), a.chunk):
                chunk = idx[k : k + a.chunk]
                lines = [f"when {ev} {{"]
                for n, i in enumerate(chunk):
                    lines.append(
                        f"  set c {{{cases[i]['call']}}}; set rc [catch {{eval $c}} r]; regsub -all {{[\\r\\n|]+}} $r {{ / }} r"
                    )
                    lines.append(
                        f'  log local0. "BNCam|{i}|$rc|[string range $r 0 160]|end"'
                    )
                lines.append("}")
                lab.load("ltm rule /Common/bnc_asmr {\n" + "\n".join(lines) + "\n}\n")
                time.sleep(1)
                lab.client(TRAFFIC)
                time.sleep(3)
                for l in lab.bigip(
                    "grep -h 'BNCam|' /var/log/ltm | tail -400"
                ).stdout.splitlines():
                    l = l[l.find("BNCam|") :]
                    p = l.split("|")
                    if len(p) >= 4 and p[-1] == "end" and p[1].isdigit():
                        cases[int(p[1])]["runtime_module"] = {
                            "rc": int(p[2]),
                            "result": "|".join(p[3:-1]),
                            "event": ev,
                            "module": "asm",
                        }
                print(
                    f"asm {ev}: {min(k + a.chunk, len(idx))}/{len(idx)}",
                    file=sys.stderr,
                    flush=True,
                )
    finally:
        lab.delete(("ltm rule", "/Common/bnc_asmr"))
        if not a.keep:
            lab.bigip(
                f"tmsh modify ltm virtual {VS} policies delete {{ {LTMP} }} 2>&1 >/dev/null"
            )
            lab.delete(("ltm virtual", VS), ("ltm pool", POOL))
            lab.bigip(
                f"tmsh delete ltm policy {LTMP} 2>&1; tmsh delete asm policy {ASMP} 2>&1"
            )
    done = sum(1 for i in mine if cases[i].get("runtime_module"))
    print(f"asm commands with a runtime outcome: {done}/{len(mine)}", file=sys.stderr)
    json.dump(d, sys.stdout)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
