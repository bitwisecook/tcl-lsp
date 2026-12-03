#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Summarise argspec.py results per command: loader verdict and run-time outcome of every generated call, run-time
usage strings, and the calls where the loader and TMM disagree.

Usage: argspec_report.py RESULTS_JSON [GTM_JSON] > summary.json

The checker grammar is not reproduced: each case carries only the generated call, its label, the event used, the
loader's messages and TMM's result.
"""

from __future__ import annotations

import json
import re
import sys
from collections import Counter, defaultdict

ARITY = re.compile(
    r"wrong # args|Invalid number of arguments|incorrect number of arguments|Insufficient parameters|"
    r"Incorrect number of parameters|wrong # of arguments|wrong number of arguments",
    re.IGNORECASE,
)
TYPE = re.compile(
    r"expected (integer|boolean|floating|double)|bad IP address|bad option|must be|invalid destination|"
    r"Type mismatch|Unrecognized message type|is invalid integer|bad subscriber|invalid [a-z ]*format",
    re.IGNORECASE,
)
STATE = re.compile(
    r"Operation not supported|from this context|No pcb found|hudfilter not reached|not in chain|"
    r"Unable to find|No HTTP header is cached|Multiple redirect|after responding|Unsupported event|"
    r"not enabled|Invalid context|Failed on current side|ERR_NOT_SUPPORTED|not available",
    re.IGNORECASE,
)
OBJECT = re.compile(
    r"no such (pool|node|virtual|class|data|profile)|Could not find|failed to find|not found",
    re.IGNORECASE,
)
VALUE = re.compile(
    r"Could not parse|Invalid ASN1|Error in getting|ERR_ARG|ERR_VAL|ERR_VERSION|Illegal argument|Not found",
    re.IGNORECASE,
)


def classify(rt: dict | None) -> str:
    if not rt:
        return "not run"
    if rt.get("rc") is None:
        return "crash" if "crashed" in rt.get("result", "") else "no result"
    if rt["rc"] != 1:
        return "ok" if rt["rc"] == 0 else f"code {rt['rc']}"
    r = rt["result"]
    if r.startswith("invalid command name"):
        return "absent at run time"
    for name, rx in (
        ("arity", ARITY),
        ("type", TYPE),
        ("state", STATE),
        ("object", OBJECT),
        ("value", VALUE),
    ):
        if rx.search(r):
            return name
    return "other"


def best_runtime(c: dict) -> dict | None:
    """The module pass (right profiles, right event) wins over the generic pass when it produced an outcome."""
    m = c.get("runtime_module")
    if m and m.get("rc") is not None:
        return m
    return c.get("runtime") or m


def main() -> int:
    with open(sys.argv[1]) as _json_stream:
        d = json.load(_json_stream)
    cases = d["cases"]
    per = defaultdict(lambda: {"forms": defaultdict(list)})
    usage = defaultdict(set)
    for c in cases:
        rt = best_runtime(c)
        cls = classify(rt)
        lv = (c.get("loader") or {}).get("verdict")
        rec = {
            "label": c["label"],
            "call": c["call"],
            "event": (rt or {}).get("event") or c.get("event"),
            "loader": lv,
            "loader_messages": (c.get("loader") or {}).get("messages", []),
            "runtime": cls,
            "runtime_result": (rt or {}).get("result"),
        }
        per[c["command"]]["forms"][str(c["form"])].append(rec)
        m = re.search(
            r'wrong # args: should be "([^"]*)"', (rt or {}).get("result") or ""
        )
        if m:
            usage[c["command"]].add(m.group(1))
    if len(sys.argv) > 2:
        with open(sys.argv[2]) as _json_stream:
            g = json.load(_json_stream)
        for c in g["cases"]:
            rt = c.get("runtime")
            cls = classify(rt)
            per["gtm " + c["command"]]["forms"]["0"].append(
                {
                    "label": c["args"] or "no arguments",
                    "call": c["call"],
                    "event": "DNS_REQUEST (gtm rule)",
                    "loader": (c.get("loader") or {}).get("verdict"),
                    "loader_messages": (c.get("loader") or {}).get("messages", []),
                    "runtime": cls,
                    "runtime_result": (rt or {}).get("result"),
                }
            )
    out = {"commands": {}, "summary": {}}
    tot, dis1, dis2 = Counter(), [], []
    for cmd, v in sorted(per.items()):
        recs = [r for f in v["forms"].values() for r in f]
        for r in recs:
            tot[(r["loader"], r["runtime"])] += 1
            if r["loader"] == "error" and r["runtime"] == "ok":
                dis1.append(
                    {
                        "command": cmd,
                        "call": r["call"],
                        "loader": r["loader_messages"][-1:]
                        if r["loader_messages"]
                        else [],
                    }
                )
            if r["loader"] in ("ok", "warning") and r["runtime"] in ("arity", "type"):
                dis2.append(
                    {"command": cmd, "call": r["call"], "runtime": r["runtime_result"]}
                )
        out["commands"][cmd] = {
            "forms": v["forms"],
            "runtime_usage": sorted(usage.get(cmd, ())),
            "outcomes": dict(Counter(f"{r['loader']}/{r['runtime']}" for r in recs)),
        }
    out["summary"] = {
        "commands": len(per),
        "cases": sum(tot.values()),
        "loader_by_runtime": {f"{a}/{b}": n for (a, b), n in tot.most_common()},
        "loader_refuses_runtime_accepts": dis1,
        "loader_accepts_runtime_rejects_arguments": dis2,
        "absent_at_runtime": sorted(
            {
                c
                for c, v in out["commands"].items()
                if any(
                    r["runtime"] == "absent at run time"
                    for f in v["forms"].values()
                    for r in f
                )
            }
        ),
        "crashes": [
            {"command": c, "call": r["call"]}
            for c, v in out["commands"].items()
            for f in v["forms"].values()
            for r in f
            if r["runtime"] == "crash"
        ],
    }
    json.dump(out, sys.stdout, indent=1)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
