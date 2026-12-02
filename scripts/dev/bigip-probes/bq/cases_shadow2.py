#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Shadowing in TMM, second sequence: commands the 8.4 byte compiler inlines (`incr`, `string length`), the `unknown`
handler, and F5's own non-namespaced commands (`table`, `class`). Same method as cases_shadow.py: one ordered sequence
between two `bigstart restart tmm`; a check rule that was loaded BEFORE the overrides stays loaded throughout (its
bytecode was compiled before them) and a second check rule is loaded fresh at each step. Run: python3 cases_shadow2.py
"""

from __future__ import annotations

import json
import os
import time
from pathlib import Path

import cases_shadow
import lab

RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
V = "http://192.168.9.24:19912"
RA, RO, RN = "/Common/bnc_ra", "/Common/bnc_rold", "/Common/bnc_rnew"
SPREAD = f"for i in $(seq 1 16); do curl -s -m3 -o /dev/null {V}/u$i; done"

Q = (
    "Shadowing of F5-provided commands, second sequence (follow-up to "
    "[tmm-command-shadowing](../bigip/questions/tmm-command-shadowing.md)): can a run-time `proc` replace a command "
    "that Tcl 8.4 compiles inline (`incr`, `string length`), and does the replacement reach a rule compiled before it? "
    "Does defining `::unknown` make unknown commands succeed? Can F5's own top-level commands `table` and `class` be "
    "wrapped? The LSP needs to know which overrides are effective to flag them."
)


def check(who: str) -> str:
    return (
        "when HTTP_REQUEST {\n"
        "  set out {}\n  set n 1\n"
        '  lappend out "incr=[catch {incr n} r]:$r"\n'
        '  lappend out "slen=[catch {string length abc} r]:$r"\n'
        '  set h bnqnope\n  lappend out "unknown=[catch {$h a b} r]:$r"\n'
        '  lappend out "table=[catch {table lookup -notouch bnqk} r]:$r"\n'
        '  lappend out "class=[catch {class exists bnq_none} r]:$r"\n'
        f'  log local0. "BNCs2|STEP|{who}|tmm[TMM::cmp_unit]|[join $out |]"\n'
        "  HTTP::respond 200 content ok\n}"
    )


DEFS = [
    (
        "shadow2-00-baseline",
        "Shadowing sequence 2, step 0: baseline after a TMM restart",
        None,
    ),
    (
        "shadow2-c1-proc-incr",
        "Shadowing sequence 2, step C1: `proc ::incr` from `RULE_INIT`",
        "proc ::incr {args} { return shadow-incr }",
    ),
    (
        "shadow2-c2-proc-string",
        "Shadowing sequence 2, step C2: `rename ::string` and a wrapper proc from `RULE_INIT`",
        'rename ::string ::bnq_native_string; proc ::string {args} { if {[lindex $args 0] eq "length"} { return shadow-len } ; uplevel 1 [linsert $args 0 ::bnq_native_string] }',
    ),
    (
        "shadow2-c3-proc-unknown",
        "Shadowing sequence 2, step C3: `proc ::unknown` from `RULE_INIT`",
        'proc ::unknown {args} { return "unknown-handled:$args" }',
    ),
    (
        "shadow2-c4-wrap-table",
        "Shadowing sequence 2, step C4: `rename` wrap of `::table` from `RULE_INIT`",
        'rename ::table ::bnq_native_table; proc ::table {args} { return "wrapped-table:[llength $args]" }',
    ),
    (
        "shadow2-c5-proc-class",
        "Shadowing sequence 2, step C5: `proc ::class` from `RULE_INIT`",
        "proc ::class {args} { return shadow-class }",
    ),
    (
        "shadow2-c6-after-rules-deleted",
        "Shadowing sequence 2, step C6: both check rules after every shadowing rule was deleted",
        None,
    ),
    (
        "shadow2-99-after-tmm-restart",
        "Shadowing sequence 2, step 99: baseline after `bigstart restart tmm`",
        None,
    ),
]


def main() -> int:
    lab.require_absent(
        ("ltm virtual", "/Common/bnc_vs"),
        ("ltm rule", RO),
        ("ltm rule", RN),
        ("ltm rule", RA),
    )
    lab.bigip("bigstart restart tmm")
    cases_shadow.wait_tmm()
    lab.ensure_backend()
    rc, out = lab.load(
        f"ltm rule {RO} {{\n{check('old').replace('STEP', 'loaded-at-start')}\n}}\n"
    )
    assert rc == 0, out
    try:
        for i, (slug, title, d) in enumerate(DEFS):
            if slug == "shadow2-99-after-tmm-restart":
                lab.bigip("bigstart restart tmm")
                cases_shadow.wait_tmm()
            runs = []
            if d:
                body = f'when RULE_INIT {{ set d {{{d}}}; set c [catch {{uplevel #0 $d}} r]; log local0. "BNCs2|{slug}|define|tmm[TMM::cmp_unit]|$c|$r" }}'
                runs.append(
                    lab.run_case({RA: body}, [], "BNCs2", pool=False, attach=False)
                )
            # the old rule stays loaded; the new one is fresh each step; both are attached to one virtual server
            runs.append(
                lab.run_case(
                    {RN: check("new").replace("STEP", slug)},
                    [SPREAD],
                    "BNCs2",
                    pool=False,
                    attach_rules=[RO, RN],
                )
            )
            r = {
                "slug": slug,
                "title": title,
                "order": i,
                "runs": runs,
                "old_rule": check("old").replace("STEP", "loaded-at-start"),
            }
            (RUNS / f"{slug}.json").write_text(json.dumps(r, indent=1))
            print("==", slug)
            for run in runs:
                for l in run.get("log", [])[:20]:
                    print("  ", l[:260])
    finally:
        lab.delete(
            ("ltm virtual", "/Common/bnc_vs"),
            ("ltm rule", RN),
            ("ltm rule", RA),
            ("ltm rule", RO),
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
