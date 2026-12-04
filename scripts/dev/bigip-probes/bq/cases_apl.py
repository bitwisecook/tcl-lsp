# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""The APL variable-publication rows of the apl-variable-geometry question, observed from the iApp implementation.

Each case: a template whose presentation declares the fields, a service created with `tmsh create sys application
service … variables add { … }` (which runs the implementation), and an implementation that reports how the field reached
Tcl. Template refusals are results. Run: python3 cases_apl.py [case ...]; raw results in $BQ_RUNS/apl-<case>.json."""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

import lab

RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
Q = (
    "`experiments/name-handling/apl-source-variable-geometry/f5-questions.md`, row {row}: how does an APL presentation field "
    "become a Tcl variable in the iApp implementation? The LSP's APL model assumes a `section__field` global; nothing "
    "on record measured the operand forms, collisions, punctuation, repetition, namespace context or source roles."
)
CASES = {}


def case(name, row, pres, variables, obs, note=""):
    CASES[name] = {
        "row": row,
        "pres": pres,
        "variables": variables,
        "obs": obs,
        "note": note,
    }


case(
    "simple-operand-forms",
    "Simple",
    "section basic {\n  string addr\n}\n",
    "basic__addr { value ROOT }",
    [
        ("dollar-global", "set x $::basic__addr"),
        ("dollar-triple-colon", "set x $:::basic__addr"),
        ("braced-single-colon", "set x ${:basic__addr}"),
        ("dollar-plain", "set x $basic__addr"),
        ("braced-global", "set x ${::basic__addr}"),
        ("set-global", "set ::basic__addr"),
        (
            "info-exists",
            "list [info exists ::basic__addr] [info exists basic__addr] [info exists ::basic::addr] [info exists basic.addr]",
        ),
        (
            "frame",
            "list [namespace current] [info level] [info vars basic*] [info globals basic*]",
        ),
        ("absent-field", "set x $::basic__nosuch"),
    ],
)
case(
    "nested-table-forms",
    "Nested table",
    "section ssl {\n  table members {\n    string port\n    string host\n  }\n}\n",
    "",
    [
        ("globals", "lsort [info globals ssl*]"),
        ("scalar", "list [array exists ::ssl__members] [llength $::ssl__members]"),
        ("row0", "lindex $::ssl__members 0"),
        ("port-var", "info exists ::ssl__members__port"),
        ("iapp-get-items", "list [catch {iapp::get_items ::ssl__members} r] $r"),
        ("braced", "set x ${::ssl__members}"),
    ],
)
case(
    "existing-underscores",
    "Existing underscores",
    "section s {\n  string member_addr\n  string member__addr\n}\nsection s__member {\n  string addr\n}\n",
    "s__member_addr { value ONE } s__member__addr { value TWO } s__member__addr { value THREE }",
    [
        ("globals", "lsort [info globals s__*]"),
        (
            "values",
            "set out {}; foreach v [lsort [info globals s__*]] { lappend out $v [set ::$v] }; set out",
        ),
    ],
    "The service supplies `s__member__addr` twice (TWO, then THREE) because both `s.member__addr` and `s__member.addr` map to that label.",
)
for label, field in (
    ("dot", "a.b"),
    ("lone-colon", "a:b"),
    ("colon-run", "a::b"),
    ("hyphen", "a-b"),
    ("non-ascii", "adrè"),
    ("digit-first", "1a"),
    ("double-underscore-start", "__a"),
):
    case(
        f"punctuation-{label}",
        "Punctuation",
        f"section p {{\n  string {field}\n}}\n",
        f"p__{field} {{ value P }}",
        [("globals", "lsort [info globals p__*]"), ("value", f"set ::p__{field}")],
    )
case(
    "repeated-field",
    "Repeated declaration",
    "section r {\n  string f\n  string f\n}\n",
    "r__f { value R }",
    [("globals", "lsort [info globals r__*]"), ("value", "set ::r__f")],
)
case(
    "repeated-section",
    "Repeated declaration",
    "section r {\n  string f\n}\nsection r {\n  string g\n}\n",
    "r__f { value F } r__g { value G }",
    [("globals", "lsort [info globals r__*]")],
)
case(
    "namespace-context",
    "Namespace context",
    "section basic {\n  string addr\n}\n",
    "basic__addr { value ROOT }",
    [
        (
            "proc-plain",
            "proc ::bnq_apl_p {} { return [list [catch {set basic__addr} r] $r] }; ::bnq_apl_p",
        ),
        ("proc-global", "proc ::bnq_apl_q {} { return $::basic__addr }; ::bnq_apl_q"),
        (
            "proc-global-decl",
            "proc ::bnq_apl_r {} { global basic__addr; return $basic__addr }; ::bnq_apl_r",
        ),
        (
            "namespace-eval-plain",
            "namespace eval ::bnq_apl_ns { list [catch {set basic__addr} r] $r [namespace current] }",
        ),
        (
            "namespace-eval-variable",
            "namespace eval ::bnq_apl_ns { list [info exists ::bnq_apl_ns::basic__addr] [catch {variable basic__addr; set basic__addr} r] $r }",
        ),
        ("upvar-0", "upvar #0 basic__addr link; set link"),
        (
            "trace-is-variable",
            "list [trace vinfo ::basic__addr] [array exists ::basic__addr]",
        ),
    ],
)
case(
    "source-roles",
    "Source roles",
    "section basic {\n  string addr\n}\n",
    "basic__addr { value ROOT }",
    [
        ("comment", "# $::basic__addr\nset x comment-only"),
        ("list-braced", "list {$::basic__addr}"),
        ("list-escaped", "list \\$::basic__addr"),
        ("list-quoted", 'list "$::basic__addr"'),
        ("expr-braced", 'expr {$::basic__addr eq "ROOT"}'),
        (
            "proc-body-literal",
            "proc ::bnq_apl_b {} {return $::basic__addr}; info body ::bnq_apl_b",
        ),
        ("proc-body-run", "::bnq_apl_b"),
        ("absent-control", "list [catch {set ::basic__nosuch} r] $r"),
    ],
)


case(
    "existing-underscores-single-value",
    "Existing underscores",
    "section s {\n  string member_addr\n  string member__addr\n}\nsection s__member {\n  string addr\n}\n",
    "s__member_addr { value ONE } s__member__addr { value TWO }",
    [
        ("globals", "lsort [info globals s__*]"),
        (
            "values",
            "set out {}; foreach v [lsort [info globals s__*]] { lappend out $v [set ::$v] }; set out",
        ),
    ],
    "The colliding label `s__member__addr` is supplied once; `s.member__addr` and `s__member.addr` both map to it.",
)


def run(name):
    c = CASES[name]
    body = lab.probe_body(c["obs"])
    create = f"variables add {{ {c['variables']} }}" if c["variables"] else ""
    if name == "nested-table-forms":
        create = 'tables add { ssl__members { column-names { port host } rows { { row { 443 h1 } } { row { 8443 "h 2" } } } } }'
    r = lab.run_iapp(body, presentation=c["pres"], create_args=create)
    r.update(
        question=Q.format(row=c["row"]),
        title=f"APL publication, {c['row']}: {name}",
        note=c["note"],
    )
    (RUNS / f"apl-{name}.json").write_text(json.dumps(r, indent=1))
    print(
        "==",
        name,
        r["load"][0]["rc"],
        r.get("create_rc"),
        (r.get("create_out") or "")[:200],
        r["load"][0]["out"][-250:] if r["load"][0]["rc"] else "",
    )
    for l in r.get("log_create") or []:
        print("  ", l[:250])
    return r


if __name__ == "__main__":
    for n in sys.argv[1:] or list(CASES):
        run(n)
