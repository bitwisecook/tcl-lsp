# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Shadowing F5-provided commands in TMM: what a rule can replace, how far it reaches, how long it lasts.

The cases run as ONE ordered sequence on a freshly restarted TMM, because a run-time replacement persists in every
TMM interpreter after its rule is deleted. Each step's evidence names the steps before it. The sequence ends with
`bigstart restart tmm` and a clean baseline. Run: python3 cases_shadow.py
"""

from __future__ import annotations

import json
import os
import time
from pathlib import Path

import lab

RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
V = "http://192.168.9.24:19912"
RA, RB = "/Common/bnc_ra", "/Common/bnc_rb"
SPREAD = f"for i in $(seq 1 16); do curl -s -m3 -o /dev/null -H 'Host: host.example' {V}/u$i; done"
ONE = f"curl -s -m3 -o /dev/null -H 'Host: host.example' {V}/one"

Q = (
    "Shadowing of F5-provided commands (follow-up to the XC request's `proc HTTP::path` case): an iRule cannot declare "
    "`proc HTTP::path` at the top level, yet the same proc created at run time replaced the native getter. Which F5 and "
    "Tcl commands can a rule replace, unintentionally or not, through which spellings; does the replacement reach other "
    "rules and other TMMs; does deleting the rule undo it; and can it be undone without restarting TMM? Code that "
    "defines helper procs dynamically can silently change every other rule on the appliance, which the LSP should flag."
)

BASE = (
    "when HTTP_REQUEST {\n"
    "  set out {}\n"
    "  foreach {l s} {uri {HTTP::uri} host {HTTP::host} b64 {b64encode x} lsearch {lsearch {a b} b} cip {IP::client_addr} "
    "procs {info procs ::*::*} gprocs {info procs ::bnq*}} {\n"
    '    lappend out "$l=[catch {eval $s} r]:$r"\n  }\n'
    '  log local0. "BNCsh|STEP|tmm[TMM::cmp_unit]|[join $out |]"\n'
    "  HTTP::respond 200 content ok\n}"
)

STEPS: list[dict] = []


def step(slug, title, note, rules=None, traffic=None, baseline=True):
    STEPS.append(
        {
            "slug": slug,
            "title": title,
            "note": note,
            "rules": rules or {},
            "traffic": traffic or [],
            "baseline": baseline,
        }
    )


step(
    "shadow-00-baseline",
    "Shadowing sequence 0: baseline after a TMM restart",
    "TMM was restarted immediately before this step.",
)

for name, native_use, call_args in (
    ("log", 'log local0. "BNCsh|A|log|native-ran"', ""),
    ("pool", "pool /Common/bnc_pool", ""),
    ("b64encode", 'log local0. "BNCsh|A|b64encode|native=[b64encode x]"', " x"),
    ("lsearch", 'log local0. "BNCsh|A|lsearch|native=[lsearch {a b} b]"', " {a b} b"),
    (
        "string",
        'log local0. "BNCsh|A|string|native=[string length abc]"',
        " length abc",
    ),
    ("HTTP_uri", 'log local0. "BNCsh|A|HTTP_uri|native=[HTTP::uri]"', ""),
):
    step(
        f"shadow-a-top-level-proc-{name}",
        f"Shadowing sequence A: a top-level rule proc named `{name}`",
        f"An unqualified top-level `proc {name}` beside a handler that uses the native command and then `call {name}`.",
        {
            RA: f"proc {name} {{args}} {{ return proc-{name} }}\n"
            f'when HTTP_REQUEST {{ {native_use}; log local0. "BNCsh|A|{name}|call=[call {name}{call_args}]|info=[info commands {name}]"; HTTP::respond 200 content ok }}'
        },
        [ONE],
        baseline=False,
    )

step(
    "shadow-b1-one-tmm-request",
    "Shadowing sequence B1: `proc ::HTTP::uri` created inside one request",
    "One request runs a rule that reads `HTTP::uri`, creates `proc ::HTTP::uri` from a variable, then reads it again with "
    "the same literal and a computed head. Only the TMM that handled that request runs the definition.",
    {
        RA: "when HTTP_REQUEST { set before [HTTP::uri]; set d {proc ::HTTP::uri {} { return /shadow-uri }}; set c [catch {uplevel #0 $d} r]; "
        'set h HTTP::uri; log local0. "BNCsh|B1|tmm[TMM::cmp_unit]|define=$c|before=$before|after=[HTTP::uri]|computed=[$h]"; HTTP::respond 200 content ok }'
    },
    [ONE],
)
step(
    "shadow-b2-rename-wrap-host",
    "Shadowing sequence B2: wrapping `HTTP::host` through `rename` in `RULE_INIT`",
    "`RULE_INIT` renames the native `::HTTP::host` to `::bnq_native_host` and defines a wrapper proc that calls it.",
    {
        RA: 'when RULE_INIT { set d {rename ::HTTP::host ::bnq_native_host; proc ::HTTP::host {args} { return "wrapped:[uplevel 1 [linsert $args 0 ::bnq_native_host]]" }}; '
        'set c [catch {uplevel #0 $d} r]; log local0. "BNCsh|B2|tmm[TMM::cmp_unit]|$c|$r" }'
    },
)
step(
    "shadow-b3-delete-b64encode",
    "Shadowing sequence B3: deleting `b64encode` with `rename` in `RULE_INIT`",
    "`RULE_INIT` runs `rename ::b64encode {}`. The next step loads a new rule that uses `b64encode` literally.",
    {
        RA: 'when RULE_INIT { set d {rename ::b64encode {}}; set c [catch {uplevel #0 $d} r]; log local0. "BNCsh|B3|tmm[TMM::cmp_unit]|$c|$r" }'
    },
)
step(
    "shadow-b3b-literal-after-delete",
    "Shadowing sequence B3b: a new rule using `b64encode` after it was deleted",
    "Load acceptance of a literal `b64encode` call after the command was removed from every TMM, and its run-time result.",
    {
        RA: 'when HTTP_REQUEST { set c [catch {b64encode x} r]; log local0. "BNCsh|B3b|tmm[TMM::cmp_unit]|$c|$r"; HTTP::respond 200 content ok }'
    },
    [ONE],
)
step(
    "shadow-b4-tcl-builtin-lsearch",
    "Shadowing sequence B4: replacing the Tcl builtin `lsearch` in `RULE_INIT`",
    "",
    {
        RA: 'when RULE_INIT { set d {proc ::lsearch {args} { return shadow-lsearch }}; set c [catch {uplevel #0 $d} r]; log local0. "BNCsh|B4|tmm[TMM::cmp_unit]|$c|$r" }'
    },
)
step(
    "shadow-b5-namespace-eval-ip",
    "Shadowing sequence B5: `namespace eval ::IP { proc client_addr }` in `RULE_INIT`",
    "",
    {
        RA: 'when RULE_INIT { set d {namespace eval ::IP { proc client_addr {args} { return 203.0.113.9 } }}; set c [catch {uplevel #0 $d} r]; log local0. "BNCsh|B5|tmm[TMM::cmp_unit]|$c|$r" }'
    },
)
step(
    "shadow-b6-after-rules-deleted",
    "Shadowing sequence B6: baseline after every shadowing rule was deleted",
    "All rules of steps B1 to B5 have been deleted; only the baseline rule is loaded.",
)
step(
    "shadow-b7-restore-by-rename",
    "Shadowing sequence B7: restoring `HTTP::host` by renaming the saved native back",
    "`RULE_INIT` deletes the wrapper proc and renames `::bnq_native_host` back to `::HTTP::host`; then `::HTTP::uri`, "
    "`::lsearch` and `::IP::client_addr` procs are deleted with `rename … {}`.",
    {
        RA: "when RULE_INIT { set d {rename ::HTTP::host {}; rename ::bnq_native_host ::HTTP::host}; set c [catch {uplevel #0 $d} r]; "
        "set d2 {foreach p {::HTTP::uri ::lsearch ::IP::client_addr} { catch {rename $p {}} }}; set c2 [catch {uplevel #0 $d2} r2]; "
        'log local0. "BNCsh|B7|tmm[TMM::cmp_unit]|$c|$r|$c2|$r2" }'
    },
)
step(
    "shadow-b7b-after-restore",
    "Shadowing sequence B7b: baseline after the restore attempt",
    "",
)
step(
    "shadow-99-after-tmm-restart",
    "Shadowing sequence 99: baseline after `bigstart restart tmm`",
    "TMM was restarted before this step.",
)


def wait_tmm():
    for _ in range(60):
        if lab.bigip(
            "tail -50 /var/log/ltm | grep -c 'HA reports tmm ready'"
        ).stdout.strip() not in ("", "0"):
            break
        time.sleep(5)
    time.sleep(20)


def run_step(i, s):
    tag = "BNCsh"
    results = []
    if s["rules"]:
        traffic = s["traffic"]
        attach = bool(traffic)
        r = lab.run_case(
            s["rules"],
            traffic,
            tag,
            pool=True,
            attach=attach,
            profiles="tcp {} http {}" if attach else None,
        )
        results.append(r)
    if s["baseline"]:
        r = lab.run_case(
            {RB: BASE.replace("STEP", s["slug"])}, [SPREAD], tag, pool=False
        )
        results.append(r)
    out = {
        "slug": s["slug"],
        "title": s["title"],
        "note": s["note"],
        "order": i,
        "runs": results,
    }
    (RUNS / f"{s['slug']}.json").write_text(json.dumps(out, indent=1))
    print("==", s["slug"])
    for r in results:
        for ld in r["load"]:
            if ld["rc"] != 0:
                print("  LOAD", ld["rc"], ld["out"][-300:])
        for l in sorted(set(r["log"])):
            print("  ", l[:300])
        for e in r.get("errors", [])[:3]:
            print("  ERR", e[e.find("TCL error") :][:200])
        print("  cleanup", r["cleanup"])


def main() -> int:
    lab.bigip("bigstart restart tmm")
    wait_tmm()
    for i, s in enumerate(STEPS):
        if s["slug"] == "shadow-99-after-tmm-restart":
            lab.bigip("bigstart restart tmm")
            wait_tmm()
        run_step(i, s)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
