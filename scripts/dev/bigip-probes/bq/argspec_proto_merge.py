#!/usr/bin/env python3
# tcl-lsp — Copyright (C) 2026 James Deucker (bitwisecook) — SPDX: AGPL-3.0-or-later
"""Fold argspec_proto.py per-family results (RUNS/proto/*.json) into the shared case file as `runtime_module`.

Several families may cover the same case (a first attempt, a debug run, the context that finally worked). Each case keeps
its best outcome: executed (rc 0) over a rejection by the command or loader (rc 1) over no result (rc unset); among equal
outcomes the later file wins.
Usage: argspec_proto_merge.py [FAMILY ...]   (default: every file in RUNS/proto)
"""

import glob
import json
import os
import sys

RUNS = "/tmp/claude-501/bq/runs"
MERGED = f"{RUNS}/argspec-merged.json"


def rank(r):
    return {0: 2, 1: 1}.get(r.get("rc"), 0)


with open(MERGED) as _json_stream:
    b = json.load(_json_stream)
files = [f"{RUNS}/proto/{f}.json" for f in sys.argv[1:]] or sorted(
    glob.glob(f"{RUNS}/proto/*.json")
)
for path in files:
    with open(path) as source:
        res = json.load(source)
    n = 0
    for i, rec in res.items():
        c = b["cases"][int(i)]
        old = c.get("runtime_module")
        if old and rank(old) > rank(rec):
            continue
        c["runtime_module"] = rec
        n += 1
    print(f"{os.path.basename(path)}: {n}/{len(res)} merged")
with open(MERGED, "w") as _json_stream:
    json.dump(b, _json_stream)
