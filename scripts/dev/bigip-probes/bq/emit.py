#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Write evidence/tcl/bigip-<slug>.md for every raw run in $BQ_RUNS (or the named runs)."""

import json, os, sys
from pathlib import Path

import record

SHADOW_SD_Q = (
    "Shadowing of F5-provided commands outside TMM: does a proc, a command override (`iapp::is`, "
    "`tmsh::get_name`) or a global made by one scriptd execution persist into a later iApp implementation, iCall "
    "script or `cli script`? TMM keeps such changes in every interpreter after the rule is gone; the LSP needs to "
    "know whether scriptd-hosted code can leak the same way."
)
RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
CTX_TITLE = {
    "tmm": "TMM `RULE_INIT`",
    "cli": "`cli script`",
    "iapp": "iApp implementation",
    "icall": "iCall",
    "tclsh8.4": "on-box tclsh 8.4",
    "tclsh8.5": "on-box tclsh 8.5",
}


def main() -> int:
    # tmsh-mv-pool-references is shell, not Tcl: it is recorded in evidence/bigip/ by hand.
    names = sys.argv[1:] or sorted(
        p.stem
        for p in RUNS.glob("*.json")
        if p.stem != "tmsh-mv-pool-references" and not p.stem.startswith("pure")
    )
    for n in names:
        r = json.loads((RUNS / f"{n}.json").read_text())
        if n.startswith("shadow-sd-"):
            prev = (
                "This is step "
                + str(r["order"])
                + " of an ordered scriptd sequence (`shadow-sd-0` .. `shadow-sd-5`); "
                "step 1 defined the helper and overrides, step 5 ran after `bigstart restart scriptd`."
            )
            p = record.write_context("bq-" + n, r["title"], SHADOW_SD_Q, prev, r)
        elif n.startswith("shadow-"):
            prev = (
                "This is step "
                + str(r["order"])
                + " of one ordered sequence that began with `bigstart restart tmm` "
                "and ended with another (`shadow-00` .. `shadow-99`). A run-time replacement persists in every TMM "
                "interpreter after its rule is deleted, so each step sees the steps before it. "
                + r["note"]
                + " The check rule logs `HTTP::uri`, `HTTP::host`, `b64encode x`, `lsearch {a b} b`, `IP::client_addr` "
                "and the procs in namespaces, for 16 requests spread over the TMMs."
            )
            import cases_shadow

            p = record.write_multi(
                "bq-" + n, r["title"], cases_shadow.Q, prev, r["runs"]
            )
        elif n.startswith("f5q-"):
            ctx = r["context"]
            label = CTX_TITLE[ctx] + (
                " (source carried as hexadecimal)" if r.get("variant") == "hex" else ""
            )
            a = (
                "The finite source is the probe the question file named, recovered from git history; it runs unchanged "
                "except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`. "
                + (
                    "Here the adapted source is carried as hexadecimal and evaluated at the global level with `uplevel #0`, "
                    "because the unchanged source was refused by this context's load-time checks (see the matching file "
                    "without `-hex`)."
                    if r.get("variant") == "hex" or ctx == "tmm" and False
                    else ""
                )
            )
            if ctx == "tmm":
                a += (
                    "In TMM the adapted source and its emitter are carried as hexadecimal and evaluated at the global level "
                    "from `RULE_INIT`, because the rule loader refuses a literal `proc` inside a `when` body."
                )
            p = record.write_context(
                "bq-" + n, f"{r['title']}: {label}", r["question"], a, r
            )
        elif n.startswith("flow-"):
            continue
        elif n.startswith("ctx-"):
            ctx = r["context"]
            slug = f"bq-{r['set']}-{ctx.replace('.', '')}"
            p = record.write_context(
                slug,
                f"{r['title']}: {CTX_TITLE[ctx]}",
                r["question"],
                "The probe body is identical in every context of this set; only the wrapper and the "
                "emitter differ. Each labelled script runs under `catch` with `eval`.",
                r,
            )
        elif n.startswith("tmsh-"):
            slug = "bq-" + n[len("tmsh-") :]
            p = record.write_context(
                slug, r["title"], r["question"], r["assumptions"], r
            )
        else:
            p = record.write(
                "bq-" + r["slug"],
                r["title"],
                r["question"],
                r.get("assumptions", ""),
                r,
            )
        print(p.relative_to(record.ROOT))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
