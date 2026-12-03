#!/usr/bin/env python3
# tcl-lsp — Copyright (C) 2026 James Deucker (bitwisecook) — SPDX: AGPL-3.0-or-later
"""Fill every argspec case that has no run-time outcome: run each, isolated (one per rule so an event-ending command
cannot block another), in the event and profile its command needs. Any case that still logs nothing is recorded
explicitly as {rc:null, result:"no result: <reason>"} so the dataset has a per-case outcome for all 6,629 calls."""

import json
import sys

import lab

MERGED = "/tmp/claude-501/bq/runs/argspec-merged.json"
# command -> (profiles, event, vs_extra, traffic); default HTTP_REQUEST
HTTPS = "curl -sk -m8 -o /dev/null --resolve bq.example:19912:192.168.9.24 'https://bq.example:19912/a?q=1'"
HTTP = (
    "curl -sS -m8 -o /dev/null -H 'Host: bq.example' 'http://192.168.9.24:19912/a?q=1'"
)


def ctx(cmd):
    if cmd.startswith(("SSL::forward_proxy", "SSL::")) or cmd == "SSL::alpn":
        return (
            "tcp {} clientssl { context clientside } http {}",
            "CLIENTSSL_CLIENTHELLO",
            "",
            " " + HTTPS if False else HTTPS,
        )
    if cmd.startswith("PROFILE::"):
        t = cmd.split("::", 1)[1]
        prof = {
            "clientssl": "clientssl { context clientside }",
            "serverssl": "serverssl { context serverside }",
            "http": "http {}",
            "httpcompression": "httpcompression {}",
            "oneconnect": "oneconnect {}",
            "fasthttp": "fasthttp {}",
            "fastL4": "fastL4 {}",
            "udp": "udp {}",
            "ftp": "ftp {}",
            "webacceleration": "webacceleration {}",
            "stream": "stream {}",
            "tcp": "tcp {}",
            "xml": "xml {}",
            "diameter": "diameter {}",
            "vdi": "vdi {}",
        }.get(t)
        base = "tcp {} http {}"
        if t == "fastL4":
            base = "fastL4 {}"
        if t == "udp":
            return ("udp {}", "HTTP_REQUEST", "", HTTP)
        return (
            base + (" " + prof if prof and prof not in base else ""),
            "HTTP_REQUEST",
            "",
            HTTP,
        )
    if cmd.startswith("HTTP::proxy"):
        return (
            "tcp {} http { proxy-type explicit }" if False else "tcp {} http {}",
            "HTTP_REQUEST",
            "",
            HTTP,
        )
    return ("tcp {} http {}", "HTTP_REQUEST", "", HTTP)


def main():
    with open(MERGED) as _json_stream:
        d = json.load(_json_stream)
    cases = d["cases"]
    gaps = [
        i
        for i, c in enumerate(cases)
        if not (c.get("runtime") or c.get("runtime_module"))
    ]
    only = set(sys.argv[1:]) if len(sys.argv) > 1 else None
    if only:
        gaps = [
            i
            for i in gaps
            if cases[i]["command"].split("::")[0] in only or cases[i]["command"] in only
        ]
    print(f"{len(gaps)} gap cases", file=sys.stderr)
    lab.ensure_backend()
    byctx = {}
    for i in gaps:
        prof, ev, vx, traf = ctx(cases[i]["command"])
        byctx.setdefault((prof, ev, vx, traf), []).append(i)
    filled = 0
    for (prof, ev, vx, traf), idxs in byctx.items():
        for i in idxs:
            try:
                r = lab.run_case(
                    {
                        "/Common/bnc_rg": f'when {ev} {{ set rc [catch {{{cases[i]["call"]}}} r]; regsub -all {{[\\r\\n|]+}} $r {{ / }} r; log local0. "BNCg5|{i}|$rc|[string range $r 0 150]|end" }}'
                    },
                    [traf],
                    "BNCg5",
                    profiles=prof,
                    pool=True,
                    wait=3,
                    vs_extra=vx,
                )
            except SystemExit:
                lab.delete(
                    ("ltm virtual", "/Common/bnc_vs"),
                    ("ltm rule", "/Common/bnc_rg"),
                    ("ltm pool", "/Common/bnc_pool"),
                )
                continue
            res = None
            for l in r.get("log", []):
                l = l[l.find("BNCg5|") :]
                p = l.split("|")
                if len(p) >= 4 and p[-1] == "end" and p[1] == str(i):
                    res = {
                        "rc": int(p[2]),
                        "result": "|".join(p[3:-1]),
                        "event": ev,
                        "module": "gapfill",
                    }
            if res:
                cases[i]["runtime_module"] = res
                filled += 1
            elif r["load"] and r["load"][-1]["rc"] != 0:
                cases[i]["runtime_module"] = {
                    "rc": None,
                    "result": f"no result: rule/VS load failed in {ev} ({r['load'][-1]['out'][:60]})",
                    "event": ev,
                    "module": "gapfill",
                }
            else:
                cases[i]["runtime_module"] = {
                    "rc": None,
                    "result": f"no result: no log line in {ev}; the command ended the event before the next statement or the event did not fire",
                    "event": ev,
                    "module": "gapfill",
                }
    with open(MERGED, "w") as _json_stream:
        json.dump(d, _json_stream)
    print(
        f"filled with a real outcome: {filled}; remaining recorded as no-result: {len(gaps) - filled}",
        file=sys.stderr,
    )


main()
