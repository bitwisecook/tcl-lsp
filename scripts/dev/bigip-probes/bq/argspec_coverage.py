#!/usr/bin/env python3
# tcl-lsp — Copyright (C) 2026 James Deucker (bitwisecook) — SPDX: AGPL-3.0-or-later
"""Strict run-time coverage per command: a command counts as exercised in TMM only when some generated call either ran
(rc 0) or was rejected by the command's own argument checking (arity / type / value / object). Context and state errors
("Unknown error" from a plugin whose filter is not in the chain, "not initialized", "from this context", …), load-only
outcomes and missing results do not count.

Usage: argspec_coverage.py [MERGED_JSON]   prints totals and the commands not exercised, grouped by namespace
"""

import json
import re
import sys
from collections import defaultdict

from argspec_report import classify

# the command's own option / value checking, phrased outside argspec_report's arity/type patterns
OWN = re.compile(
    r"mandatory option|Not enough arguments for option|Incomplete command|is not supported: |"
    r"not a json cache|-user <user> -password",
    re.IGNORECASE,
)
NOT = re.compile(r"Unknown error|from this context|not initialized", re.IGNORECASE)

COUNTS = {"ok", "arity", "type", "value", "object"}
with open(
    sys.argv[1] if len(sys.argv) > 1 else "/tmp/claude-501/bq/runs/argspec-merged.json"
) as _json_stream:
    cases = json.load(_json_stream)["cases"]
best = defaultdict(set)
for c in cases:
    for rt in (c.get("runtime"), c.get("runtime_module")):
        cls = classify(rt)
        res = (rt or {}).get("result") or ""
        if (
            cls in COUNTS or (rt or {}).get("rc") == 1 and OWN.search(res)
        ) and not NOT.search(res):
            best[c["command"]].add(cls)
        else:
            best[c["command"]]
done = sorted(k for k, v in best.items() if v)
miss = sorted(k for k, v in best.items() if not v)
print(f"exercised {len(done)}/{len(best)}")
ns = defaultdict(list)
for m in miss:
    ns[m.split("::")[0] if "::" in m else "(top)"].append(m.split("::")[-1])
for k, v in sorted(ns.items()):
    print(f"  {k}: {' '.join(v)}")
