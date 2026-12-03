# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""The same probe body in TMM RULE_INIT, tmsh cli script, iApp implementation, iCall and on-box tclsh.

plan Q11 (interpreter identity), Q12 (bundled packages), Q20 (tmsh::/iapp::/script:: inventory),
Q27-Q30 (format and clock), and bigip-name-checks section 6 items 10, 11, 13, 14 and 15 outside TMM.
Run: python3 cases_ctx.py [set-name ...]; raw results go to $BQ_RUNS/ctx-<set>-<context>.json.
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

import lab

SETS: dict[str, dict] = {}

SETS["identity"] = {
    "title": "Interpreter identity",
    "question": (
        "plan Q11: is the interpreter that runs tmsh `cli script` objects the `scriptd` build of f5-tcl (the iApp "
        "and iCall interpreter), or a third build? Item 301 models it. Known differences on record are in "
        "`tcl_platform` and `info vartype`. Each context runs the same probe body: patch level, `tcl_platform`, "
        "whether `info vartype` exists, the command count and list, the current namespace and level, "
        "`info library`, `info loaded` and the executable."
    ),
    "contexts": ["tmm", "cli", "iapp", "icall", "tclsh8.4", "tclsh8.5"],
    "obs": [
        ("patchlevel", "info patchlevel"),
        ("tclversion", "info tclversion"),
        (
            "tcl_patchLevel",
            "list [info exists ::tcl_patchLevel] [expr {[info exists ::tcl_patchLevel] ? $::tcl_patchLevel : {}}]",
        ),
        ("platform", "array get ::tcl_platform"),
        ("vartype", "info vartype ::tcl_platform"),
        (
            "vartype-scalar",
            "set ::bq_v 1; set r [info vartype ::bq_v]; unset ::bq_v; set r",
        ),
        ("ncommands", "llength [info commands]"),
        ("commands", "lsort [info commands]"),
        ("namespace", "list [namespace current] [info level]"),
        ("children", "lsort [namespace children ::]"),
        ("library", "info library"),
        ("loaded", "info loaded"),
        ("executable", "info nameofexecutable"),
        ("encoding", "encoding system"),
        ("hostname", "info hostname"),
        ("pid", "string is integer [pid]"),
    ],
}

SETS["packages"] = {
    "title": "Bundled packages",
    "question": (
        "plan Q12 (and Q22's package half): which versions of `http`, `uri`, `uuencode`, `sha256` and the other "
        "packages that `package names` lists ship with this release, and are they F5's copies or tcllib's? "
        "For each name: `package require`, `package present`, the `package ifneeded` script, and `info loaded`."
    ),
    "contexts": ["cli", "iapp", "icall", "tclsh8.4"],
    "obs": [
        ("names", "lsort [package names]"),
        (
            "each",
            (
                "set out {}; foreach p [lsort [package names]] { set c [catch {package require $p} v]; "
                "set pr [catch {package present $p} pv]; lappend out [list $p $c $v $pv] }; set out"
            ),
        ),
        (
            "ifneeded",
            (
                "set out {}; foreach p [lsort [package names]] { foreach v [package versions $p] { "
                "lappend out [list $p $v [string range [package ifneeded $p $v] 0 160]] } }; set out"
            ),
        ),
        ("loaded-after", "info loaded"),
        ("auto_path", "set ::auto_path"),
        (
            "tcllib-markers",
            (
                "set out {}; foreach p {uri http sha256 uuencode base64 md5 json} { if {![catch {package present $p} v]} "
                "{ lappend out [list $p $v [info exists ::${p}::version] [llength [info commands ::${p}::*]]] } }; set out"
            ),
        ),
    ],
}

SETS["inventory"] = {
    "title": "`tmsh::`, `iapp::` and `script::` command inventory",
    "question": (
        "plan Q20 and bigip-name-checks BIGIP-NAME-061/066: which `tmsh::`, `iapp::` and `script::` commands exist in "
        "an iApp implementation, a `cli script` and iCall, and does `tmsh::run` exist?"
    ),
    "contexts": ["cli", "iapp", "icall"],
    "obs": [
        ("tmsh", "lsort [info commands ::tmsh::*]"),
        ("tmsh-procs", "lsort [info procs ::tmsh::*]"),
        ("iapp", "lsort [info commands ::iapp::*]"),
        ("iapp-procs", "lsort [info procs ::iapp::*]"),
        ("script", "lsort [info commands ::script::*]"),
        ("tmsh-run", "info commands ::tmsh::run"),
        (
            "namespaces",
            "list [namespace children ::tmsh] [namespace children ::iapp] [namespace exists ::script]",
        ),
        ("vars-tmsh", "lsort [info vars ::tmsh::*]"),
        ("vars-iapp", "lsort [info vars ::iapp::*]"),
        ("vars-global", "lsort [info globals]"),
    ],
}

SETS["format-clock-expr"] = {
    "title": "`format`, `clock` and constant `expr` forms",
    "question": (
        "plan Q27 (`format %c` of negative values), Q28 (character model under `scriptd`), Q29 (`format %#x 0`, "
        "`%#o 8`), Q30 (`clock add`, `%Ez`, `clock scan -format`), and bigip-name-checks section 6 items 10 "
        "(`1 << 70`), 11 (string character model), 13 (octal constants), 14 (double overflow) and 15 (word "
        "comparison operators outside iRules). The constant folder and the `Family::F5Tcl` character model "
        "need the answer for each host."
    ),
    "contexts": ["tmm", "cli", "iapp", "icall", "tclsh8.4", "tclsh8.5"],
    "obs": [
        (
            "format-c",
            "set out {}; foreach v {65 -1 -127 -383 255 256 65535 65536} { set r [format %c $v]; binary scan $r H* h; lappend out $v [string length $r] $h }; set out",
        ),
        ("alt-x0", "format %#x 0"),
        ("alt-o8", "format %#o 8"),
        ("alt-o0", "format %#o 0"),
        ("alt-x255", "format %#x 255"),
        ("clock-add", "clock add 0 1 day"),
        ("clock-Ez", "clock format 0 -format %Ez -gmt 1"),
        ("clock-scan-format", "clock scan {2026-01-02} -format {%Y-%m-%d} -gmt 1"),
        ("clock-ms", "string is integer [clock milliseconds]"),
        (
            "char-model",
            'set s [encoding convertfrom utf-8 "\\xF0\\x9F\\x98\\x80"]; list [string length $s] [scan [string index $s 0] %c]',
        ),
        (
            "char-bmp",
            'set s [encoding convertfrom utf-8 "\\xE4\\xB8\\xAD"]; list [string length $s] [scan [string index $s 0] %c] [string bytelength $s]',
        ),
        (
            "shift70",
            "list [expr {1 << 70}] [expr {(1 << 70) == 0}] [expr {-(1 << 70)}]",
        ),
        (
            "shift63",
            "list [expr {1 << 63}] [expr {1 << 64}] [expr {1 << 31}] [expr {1 << 32}]",
        ),
        ("octal", "list [expr {1 + 2}] [expr {010 + 1}] [expr {-010}]"),
        ("overflow", "expr {1e308 * 10}"),
        (
            "word-ops",
            'list [expr {"abcde" contains "cd"}] [expr {"abcde" starts_with "ab"}] [expr {"abcde" ends_with "de"}] [expr {"abc" equals "abc"}]',
        ),
        ("word-bool", "list [expr {1 and 1}] [expr {not 0}] [expr {1 or 0}]"),
        ("lassign", "list [lassign {a b c} x y] $x $y"),
        ("dict", "dict create a 1"),
        (
            "wide",
            "list [expr {wide(1) << 40}] [expr {2147483647 + 1}] [expr {int(2147483648.0)}]",
        ),
    ],
}


def _parity_obs():
    out = []
    with open(
        Path(__file__).resolve().parents[1] / "suites/10-context-parity.cases"
    ) as _file_stream:
        for line in _file_stream:
            if not line.strip() or line.startswith("#"):
                continue
            cid, _cat, src = line.rstrip("\n").split("\t", 2)
            src = (
                src.replace("\\n", "\n")
                .replace("\\{", "{")
                .replace("\\}", "}")
                .replace('\\"', '"')
            )
            out.append((cid, src))
    return out


SETS["context-parity"] = {
    "title": "Four-context parse parity",
    "question": (
        "plan Q11 (parse-parity half): do the 34 grammar, newline, expression and numeral cases of "
        "`scripts/dev/bigip-probes/suites/10-context-parity.cases` parse and evaluate the same in TMM, a `cli script`, an "
        "iApp implementation, iCall and on-box tclsh? The 2026-08-26 run of this case list is only a raw transcript "
        "(`results/10-context-parity.txt`); this is the recorded rerun on 21.1. Each case is evaluated under `catch` "
        "from a variable, so a parse error is an observation."
    ),
    "contexts": ["tmm", "cli", "iapp", "icall", "tclsh8.4", "tclsh8.5"],
    "obs": _parity_obs(),
}

RUNNERS = {
    "tmm": lambda b: lab.run_tmm_ri(b),
    "cli": lab.run_cli,
    "iapp": lab.run_iapp,
    "icall": lab.run_icall,
    "tclsh8.4": lambda b: lab.run_tclsh("8.4", b),
    "tclsh8.5": lambda b: lab.run_tclsh("8.5", b),
}


def main() -> int:
    runs = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
    runs.mkdir(parents=True, exist_ok=True)
    for name in sys.argv[1:] or list(SETS):
        spec = SETS[name]
        body = lab.probe_body(spec["obs"])
        for ctx in spec["contexts"]:
            res = RUNNERS[ctx](body)
            res.update(set=name, title=spec["title"], question=spec["question"])
            (runs / f"ctx-{name}-{ctx}.json").write_text(json.dumps(res, indent=1))
            print("==", name, ctx, res.get("load"), res.get("run_rc"))
            for l in res.get("stdout") or res.get("log") or []:
                print("  ", l[:300])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
