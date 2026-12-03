# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Do procs and command overrides made by one scriptd execution (iApp implementation, iCall) persist into later
iApp, iCall and cli script executions? Ordered sequence; ends with `bigstart restart scriptd`."""

import json
import os
import time
from pathlib import Path

import lab

RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
CHECK = lab.probe_body(
    [
        (
            "helper",
            "list [info commands ::bnq_sd_helper] [catch {::bnq_sd_helper} r] $r",
        ),
        (
            "iapp-is-proc",
            "list [catch {info body ::iapp::is} b] [string range $b 0 40]",
        ),
        ("tmsh-get-name", "list [catch {::tmsh::get_name x} r] $r"),
        (
            "var",
            "list [info exists ::bnq_sd_var] [expr {[info exists ::bnq_sd_var] ? $::bnq_sd_var : {}}]",
        ),
        ("pid", "pid"),
    ]
)
DEFINE = lab.probe_body(
    [
        ("define-helper", "proc ::bnq_sd_helper {} { return helper-from-iapp }"),
        ("override-iapp-is", "proc ::iapp::is {args} { return OVERRIDDEN }"),
        (
            "override-tmsh-get-name",
            "rename ::tmsh::get_name ::bnq_sd_native_get_name; proc ::tmsh::get_name {args} { return OVERRIDDEN }",
        ),
        ("var", "set ::bnq_sd_var set-by-iapp"),
        ("pid", "pid"),
    ]
)


def main():
    seq = []
    seq.append(
        (
            "shadow-sd-0-check-before",
            "scriptd sequence 0: iApp check before any override",
            lab.run_iapp(CHECK, name="/Common/bnc_aq2"),
        )
    )
    seq.append(
        (
            "shadow-sd-1-define-in-iapp",
            "scriptd sequence 1: an iApp implementation defines a helper and overrides `iapp::is` and `tmsh::get_name`",
            lab.run_iapp(DEFINE),
        )
    )
    seq.append(
        (
            "shadow-sd-2-check-other-iapp",
            "scriptd sequence 2: a different iApp template after the override",
            lab.run_iapp(CHECK, name="/Common/bnc_aq2"),
        )
    )
    seq.append(
        (
            "shadow-sd-3-check-icall",
            "scriptd sequence 3: an iCall script after the override",
            lab.run_icall(CHECK),
        )
    )
    seq.append(
        (
            "shadow-sd-4-check-cli",
            "scriptd sequence 4: a cli script after the override",
            lab.run_cli(CHECK),
        )
    )
    lab.bigip("bigstart restart scriptd")
    time.sleep(15)
    seq.append(
        (
            "shadow-sd-5-check-after-restart",
            "scriptd sequence 5: iApp check after `bigstart restart scriptd`",
            lab.run_iapp(CHECK, name="/Common/bnc_aq2"),
        )
    )
    for i, (slug, title, r) in enumerate(seq):
        r.update(order=i, slug=slug, title=title)
        (RUNS / f"{slug}.json").write_text(json.dumps(r, indent=1))
        print("==", slug, r.get("create_rc"), r.get("run_rc"))
        for l in (
            (r.get("log_create") or []) + (r.get("log") or []) + (r.get("stdout") or [])
        ):
            print("  ", l[:200])


main()
