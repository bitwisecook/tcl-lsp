#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Run the cases of a case module (filtered by slug substring) and keep the raw run JSON locally."""

import importlib
import json
import os
import sys
from pathlib import Path

import lab

RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))


def main() -> int:
    mod = importlib.import_module(sys.argv[1])
    pat = sys.argv[2] if len(sys.argv) > 2 else ""
    exact = pat.startswith("=")
    RUNS.mkdir(parents=True, exist_ok=True)
    for c in mod.CASES:
        if (c["slug"] != pat[1:]) if exact else (pat not in c["slug"]):
            continue
        kw = {
            k: c[k]
            for k in (
                "profiles",
                "pool",
                "wait",
                "extra_conf",
                "extra_objects",
                "vs_extra",
                "attach",
                "attach_rules",
                "via",
                "extra_list",
            )
            if k in c
        }
        retries = []
        for attempt in range(6):
            r = lab.run_case(c["rules"], c["traffic"], c["tag"], **kw)
            bad = [
                l
                for l in r.get("rst", [])
                if f"to {lab.CLIENT_ADDR}:{lab.BACKEND_PORT}," in l
                and "{peer}" not in l
            ]
            if not bad:
                break
            retries.append(bad[0])
            __import__("time").sleep(15)
        r["retries"] = retries
        r.update(
            {k: c.get(k, "") for k in ("slug", "title", "question", "assumptions")}
        )
        r.setdefault("pool", c.get("pool", True))
        r.setdefault("attach", c.get("attach", True))
        (RUNS / f"{c['slug']}.json").write_text(json.dumps(r, indent=1))
        print("==", c["slug"])
        print("\n".join(x for x in __import__("record").result_text(r).splitlines()))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
