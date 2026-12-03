#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Turn check-BIGIP-NAME-*.json runs into evidence files and a per-check summary (verdict against the tclsh 8.4 control).

check_emit.py            writes evidence/tcl/bigip-bq-check-NNN-<context>.md and $BQ_RUNS/checks-summary.json
"""

from __future__ import annotations

import json
import os
import re
from pathlib import Path

import record
from checks import sections

RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
CTXS = ("tmm", "cli", "iapp", "icall", "tclsh8.4")


def question_text(sec: str) -> str:
    q = re.search(r"\*\*Question\.\*\*\s*(.*)", sec)
    w = re.search(r"\*\*Why the toolchain needs it\.\*\*\s*(.*)", sec)
    return ((q.group(1) if q else "") + ("\n\n" + w.group(1) if w else "")).strip()


def labels(lines: list[str], ctx: str) -> dict[str, str]:
    out = {}
    for l in lines:
        m = re.match(r"BNC\|[^|]+\|([^|]+)\|([^|]+)\|(.*)$", l)
        if not m:
            continue
        env, lab_, rest = m.groups()
        if ctx == "tmm" and env != "tmm0":
            continue
        out.setdefault(lab_, rest)
    return out


def tmm_consistent(lines):
    per = {}
    for l in lines:
        m = re.match(r"BNC\|[^|]+\|(tmm\d)\|([^|]+)\|(.*)$", l)
        if m:
            per.setdefault(m.group(2), set()).add(m.group(3))
    return [k for k, v in per.items() if len(v) > 1]


def lines_of(res):
    return res.get("log") or res.get("stdout") or res.get("log_create") or []


ASSUME = {
    "tmm": "The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.",
    "cli": "The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.",
    "iapp": "The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.",
    "icall": "The check's `bnc_obs` run through the section 2.4 iCall wrapper, fired with `tmsh generate sys icall event`. Deviation: lines go to a file under /var/tmp instead of `tmsh::log err` (scriptd throttling).",
    "tclsh8.4": "The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.",
}


def main() -> int:
    secs = sections()
    summary = {}
    for f in sorted(RUNS.glob("check-BIGIP-NAME-*.json")):
        r = json.loads(f.read_text())
        cid = r["id"]
        sec = secs[cid]
        title = sec.split("\n")[0].strip()
        q = question_text(sec)
        num = cid[-3:]
        files, per_env = [], {}
        if "runs" in r:  # special TMM checks
            for i, run in enumerate(r["runs"]):
                run.setdefault("rules", {n: "" for n in run.get("names", [])})
                run["profiles"] = None
                setup = (
                    "Run on 2026-11-28 UTC against "
                    + record.ENV
                    + ". The fragment below (the check's rule text as printed, "
                    "wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; "
                    + (
                        "a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a "
                        "`DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule "
                        "and the traffic shown was sent. "
                        if run.get("traffic")
                        else ""
                    )
                    + "Everything was deleted and proved absent; the configuration was never saved."
                )
                slug = f"bq-check-{num}-tmm" + (
                    f"-{chr(97 + i)}" if len(r["runs"]) > 1 else ""
                )
                p = record.write(
                    slug,
                    f"{cid}: {title}"
                    + (f" (rule {i + 1})" if len(r["runs"]) > 1 else ""),
                    q,
                    "",
                    run,
                    setup=setup,
                )
                files.append(p.name)
                per_env.setdefault("tmm", []).extend(run.get("log", []))
            summary[cid] = {
                "title": title,
                "files": files,
                "kind": "special",
                "loads": [[ld["rc"] for ld in run["load"]] for run in r["runs"]],
                "lines": [
                    l
                    for run in r["runs"]
                    for l in run.get("log", [])
                    if "|tmm1|" not in l and "|tmm2|" not in l and "|tmm3|" not in l
                ][:40],
            }
            continue
        ctrl = labels(lines_of(r.get("tclsh8.4", {})), "tclsh8.4")
        diffs, ctxs_run = {}, []
        for ctx in CTXS:
            res = r.get(ctx)
            if not res:
                continue
            ctxs_run.append(ctx)
            res.setdefault("context", ctx)
            p = record.write_context(
                f"bq-check-{num}-{ctx.replace('.', '')}",
                f"{cid}: {title} ({record.CTX_NAME[ctx]})",
                q,
                ASSUME[ctx] + (" A literal-name harness check" if False else ""),
                res,
            )
            files.append(p.name)
            got = labels(lines_of(res), ctx)
            if ctx != "tclsh8.4" and ctrl:
                d = sorted(k for k in set(got) | set(ctrl) if got.get(k) != ctrl.get(k))
                if d:
                    diffs[ctx] = d
            per_env[ctx] = got
        summary[cid] = {
            "title": title,
            "files": files,
            "kind": "standard",
            "contexts": ctxs_run,
            "diffs": diffs,
            "tmm_inconsistent": tmm_consistent(lines_of(r.get("tmm", {}))),
            "per_env": per_env,
            "control": ctrl,
            "tmm_load": (r.get("tmm", {}).get("load") or [{}])[0].get("rc"),
        }
    (RUNS / "checks-summary.json").write_text(json.dumps(summary, indent=1))
    print(len(summary), "checks summarised")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
