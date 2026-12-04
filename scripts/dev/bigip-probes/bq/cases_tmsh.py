# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""plan Q21 (transactions), Q23 (return shapes), Q24 (`mv`), Q25 (iApp folders and strict-updates), Q22 (APL tables).

Run: python3 cases_tmsh.py [case ...]; raw results go to $BQ_RUNS/tmsh-<case>.json.
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

import lab

CASES: dict[str, callable] = {}


def case(fn):
    CASES[fn.__name__.replace("_", "-")] = fn
    return fn


Q21 = (
    "plan Q21: is an iApp implementation already transactional (does an error after a `tmsh::create` undo it)? "
    "Which `tmsh::` commands are refused between `tmsh::begin_transaction` and `tmsh::commit_transaction`? "
    "Does `tmsh::create` accept `replace-all-with`?"
)


@case
def iapp_error_after_create(title="iApp implementation: an error after `tmsh::create`"):
    body = (
        lab.probe_body(
            [
                ("create", "tmsh::create ltm pool bnc_q21a"),
                ("listed", "llength [tmsh::get_config ltm pool bnc_q21a]"),
            ]
        )
        + "\nerror bnq21-abort-after-create"
    )
    insp = [
        "tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q21a one-line",
        "tmsh -q list ltm pool /Common/bnc_q21a one-line",
        "tmsh -q list sys application service /Common/bnc_aq_svc.app/bnc_aq_svc strict-updates",
    ]
    r = lab.run_iapp(body, inspect=insp)
    r["cleanup"] = (r.get("cleanup") or []) + lab.delete(
        ("ltm pool", "/Common/bnc_aq_svc.app/bnc_q21a"),
        ("ltm pool", "/Common/bnc_q21a"),
    )
    return (
        r,
        Q21,
        (
            "The implementation creates a pool, reports, then raises an uncaught `error`. `APPLIANCE` lines are "
            "`tmsh list` checks made after `execute-action definition` returned and before the service was deleted."
        ),
    )


@case
def iapp_rerun_error_after_create(
    title="iApp implementation: an error after `tmsh::create` on a re-run of an existing service",
):
    body = lab.probe_body(
        [
            ("mode", "set ::main__mode"),
            ("create", "tmsh::create ltm pool bnc_q21_$::main__mode"),
            ("visible", "llength [tmsh::get_config ltm pool bnc_q21_$::main__mode]"),
        ]
    ) + ('\nif {$::main__mode eq "fail"} { error bnq21-abort-after-create }')
    svc = "/Common/bnc_aq_svc.app/bnc_aq_svc"
    insp = [
        "tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q21_ok one-line",
        f"tmsh -q modify sys application service {svc} variables replace-all-with {{ main__mode {{ value fail }} }}",
        "tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q21_fail one-line",
        f"tmsh -q modify sys application service {svc} execute-action definition",
        "tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q21_fail one-line",
        "tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q21_ok one-line",
        f"tmsh -q list sys application service {svc} variables",
    ]
    r = lab.run_iapp(
        body,
        presentation="section main {\n  string mode\n}\n",
        create_args="variables add { main__mode { value ok } }",
        inspect=insp,
    )
    r["cleanup"] = (r.get("cleanup") or []) + lab.delete(
        ("ltm pool", "/Common/bnc_aq_svc.app/bnc_q21_ok"),
        ("ltm pool", "/Common/bnc_aq_svc.app/bnc_q21_fail"),
    )
    return (
        r,
        Q21,
        (
            "The service is created with `main__mode` = `ok`, which creates `bnc_q21_ok` and succeeds. Changing "
            "the variable to `fail` re-runs the implementation, which creates `bnc_q21_fail` and then raises an "
            "uncaught `error`; the variable change alone and then `execute-action definition` are tried in turn. `APPLIANCE` lines run in order after creation; `LOG(after)` lines are what the "
            "implementation wrote during the preceding `APPLIANCE` command."
        ),
    )


@case
def cli_transaction_surface(title="`cli script`: commands inside a transaction"):
    body = lab.probe_body(
        [
            ("begin", "tmsh::begin_transaction"),
            ("create", "tmsh::create ltm pool bnc_q21b"),
            ("get_config-in-tx", "llength [tmsh::get_config ltm pool bnc_q21b]"),
            ("list-in-tx", "tmsh::list ltm pool bnc_q21b"),
            ("modify-in-tx", "tmsh::modify ltm pool bnc_q21b description in-tx"),
            ("show-in-tx", "tmsh::show sys version"),
            ("nested-begin", "tmsh::begin_transaction"),
            ("commit", "tmsh::commit_transaction"),
            ("after-commit", "llength [tmsh::get_config ltm pool bnc_q21b]"),
            (
                "replace-all-with",
                "tmsh::create {ltm pool bnc_q21c members replace-all-with { 192.0.2.10:80 { address 192.0.2.10 } }}",
            ),
            (
                "replace-read",
                "tmsh::get_field_value [lindex [tmsh::get_config ltm pool bnc_q21c members] 0] members",
            ),
            ("cancel-begin", "tmsh::begin_transaction"),
            ("cancel-create", "tmsh::create ltm pool bnc_q21d"),
            ("cancel", "tmsh::cancel_transaction"),
            ("after-cancel", "llength [tmsh::get_config ltm pool bnc_q21d]"),
            (
                "cleanup",
                "foreach p {bnc_q21b bnc_q21c bnc_q21d} {catch {tmsh::delete ltm pool $p}}; list",
            ),
        ]
    )
    r = lab.run_cli(body)
    r["cleanup"] = (r.get("cleanup") or []) + lab.delete(
        ("ltm pool", "/Common/bnc_q21b"),
        ("ltm pool", "/Common/bnc_q21c"),
        ("ltm pool", "/Common/bnc_q21d"),
    )
    return (
        r,
        Q21,
        "Every step runs under `catch`; the pools are deleted by the script and again by the driver.",
    )


Q23 = (
    "plan Q23: what do `tmsh::get_config`, `tmsh::get_field_value`, `tmsh::get_field_names` and `tmsh::get_name` "
    "return (shape and quoting), and how does `$tmsh::argv` resolve from `script::run` when the script is run with "
    "arguments, including one with a space?"
)


@case
def cli_return_shapes(
    title="`cli script`: return shapes of the `tmsh::get_*` commands and `tmsh::argv`",
):
    pre = [
        'tmsh -q create ltm pool /Common/bnc_q23 members add { 192.0.2.11:80 192.0.2.12:8080 } description "two words"'
    ]
    for c in pre:
        lab.bigip(c)
    body = lab.probe_body(
        [
            ("argv", "list $tmsh::argc $tmsh::argv [llength $tmsh::argv]"),
            ("get_config", "tmsh::get_config ltm pool bnc_q23"),
            ("get_config-llength", "llength [tmsh::get_config ltm pool bnc_q23]"),
            (
                "get_config-all-props",
                "tmsh::get_config ltm pool bnc_q23 all-properties",
            ),
            (
                "get_name",
                "tmsh::get_name [lindex [tmsh::get_config ltm pool bnc_q23] 0]",
            ),
            (
                "get_type",
                "tmsh::get_type [lindex [tmsh::get_config ltm pool bnc_q23] 0]",
            ),
            (
                "field_names",
                "tmsh::get_field_names value [lindex [tmsh::get_config ltm pool bnc_q23] 0]",
            ),
            (
                "field_names_nested",
                "tmsh::get_field_names nested [lindex [tmsh::get_config ltm pool bnc_q23] 0]",
            ),
            (
                "description",
                "tmsh::get_field_value [lindex [tmsh::get_config ltm pool bnc_q23] 0] description",
            ),
            (
                "members",
                "tmsh::get_field_value [lindex [tmsh::get_config ltm pool bnc_q23] 0] members",
            ),
            (
                "member-names",
                "set out {}; foreach m [tmsh::get_field_value [lindex [tmsh::get_config ltm pool bnc_q23] 0] members] { lappend out [tmsh::get_name $m] }; set out",
            ),
            (
                "missing-field",
                "tmsh::get_field_value [lindex [tmsh::get_config ltm pool bnc_q23] 0] no-such-field",
            ),
            ("missing-object", "tmsh::get_config ltm pool bnc_q23_absent"),
            (
                "partition-path",
                "tmsh::get_name [lindex [tmsh::get_config ltm pool /Common/bnc_q23] 0]",
            ),
        ]
    )
    r = lab.run_cli(body, args="alpha {two words} gamma")
    r["cleanup"] = (r.get("cleanup") or []) + lab.delete(
        ("ltm pool", "/Common/bnc_q23")
    )
    r["setup"] = pre
    return (
        r,
        Q23,
        (
            "Before the run the driver created `"
            + pre[0]
            + "`. The script was run with "
            "`tmsh run cli script /Common/bnc_cq alpha {two words} gamma`."
        ),
    )


Q24 = (
    "plan Q24: does `tmsh mv ltm pool` exist on this release, and which references does it update: a virtual server's "
    "default pool, an iRule that names the pool literally, a data group value?"
)


@case
def mv_pool_references(title="`tmsh mv ltm pool` and the references to the moved pool"):
    setup = [
        "tmsh -q create ltm pool /Common/bnc_q24 members add { 192.0.2.13:80 }",
        "printf 'ltm rule /Common/bnc_q24r {\\nwhen HTTP_REQUEST { pool /Common/bnc_q24 }\\n}\\n' > /var/tmp/bnc_q24r.conf && tmsh -q load sys config merge file /var/tmp/bnc_q24r.conf; rm -f /var/tmp/bnc_q24r.conf",
        "tmsh -q create ltm virtual /Common/bnc_q24vs destination 192.0.2.200:80 ip-protocol tcp profiles add { tcp http } pool /Common/bnc_q24 rules { /Common/bnc_q24r }",
    ]
    objs = [
        ("ltm virtual", "/Common/bnc_q24vs"),
        ("ltm rule", "/Common/bnc_q24r"),
        ("ltm pool", "/Common/bnc_q24"),
        ("ltm pool", "/Common/bnc_q24b"),
    ]
    lab.require_absent(*objs)
    out = []
    try:
        for c in setup:
            out.append(
                f"SETUP $ {c}\n" + lab.bigip(c + " 2>&1; echo rc=$?").stdout.rstrip()
            )
        orig = lab.bigip("tmsh -q list sys db mcpd.mvenabled value").stdout
        out.append(
            "APPLIANCE $ tmsh -q list sys db mcpd.mvenabled value\n" + orig.rstrip()
        )
        for c in (
            "tmsh -q mv ltm pool /Common/bnc_q24 /Common/bnc_q24b",
            "tmsh -q modify sys db mcpd.mvenabled value true",
            "tmsh -q mv ltm pool /Common/bnc_q24 /Common/bnc_q24b",
            "tmsh -q list ltm pool /Common/bnc_q24 /Common/bnc_q24b one-line",
            "tmsh -q list ltm virtual /Common/bnc_q24vs pool rules",
            "tmsh -q list ltm rule /Common/bnc_q24r",
        ):
            out.append(
                f"APPLIANCE $ {c}\n"
                + lab.bigip(c + " 2>&1; echo rc=$?").stdout.rstrip()
            )
    finally:
        out.append(
            "APPLIANCE $ tmsh -q modify sys db mcpd.mvenabled value false\n"
            + lab.bigip(
                "tmsh -q modify sys db mcpd.mvenabled value false 2>&1; tmsh -q list sys db mcpd.mvenabled value"
            ).stdout.rstrip()
        )
        cl = lab.delete(*objs)
    r = {
        "context": "cli",
        "script": "\n".join(setup) + "\n",
        "extra": out,
        "cleanup": cl,
    }
    return (
        r,
        Q24,
        (
            "These are tmsh shell commands, not Tcl; the Script block lists the setup commands and the Results "
            "the `mv` attempts and readbacks. The virtual server uses a TEST-NET address and was never sent traffic."
        ),
    )


Q25 = (
    "plan Q25: in which folder do objects that an iApp implementation creates land, and how does the service's "
    "`strict-updates` setting affect a later `tmsh modify` of such an object from outside the implementation?"
)


@case
def iapp_folder_and_strict_updates(
    title="iApp implementation: where created objects land, and `strict-updates`",
):
    body = lab.probe_body(
        [
            ("app_path", "list $tmsh::app_name $tmsh::app_name_path [tmsh::pwd]"),
            ("create", "tmsh::create {ltm pool bnc_q25 members add { 192.0.2.14:80 }}"),
            ("abs-create", "tmsh::create ltm pool /Common/bnc_q25abs"),
            ("where", "tmsh::get_name [lindex [tmsh::get_config ltm pool bnc_q25] 0]"),
        ]
    )
    insp = [
        "tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q25 one-line",
        "tmsh -q list ltm pool /Common/bnc_q25abs one-line",
        "tmsh -q list sys application service /Common/bnc_aq_svc.app/bnc_aq_svc strict-updates",
        "tmsh -q modify ltm pool /Common/bnc_aq_svc.app/bnc_q25 description outside-strict",
        "tmsh -q modify sys application service /Common/bnc_aq_svc.app/bnc_aq_svc strict-updates disabled",
        "tmsh -q modify ltm pool /Common/bnc_aq_svc.app/bnc_q25 description outside-nonstrict",
        "tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q25 description",
    ]
    r = lab.run_iapp(body, inspect=insp)
    r["cleanup"] = (r.get("cleanup") or []) + lab.delete(
        ("ltm pool", "/Common/bnc_aq_svc.app/bnc_q25"),
        ("ltm pool", "/Common/bnc_q25abs"),
    )
    return (
        r,
        Q25,
        (
            "`APPLIANCE` lines ran in order after `execute-action definition`, before the service was deleted; "
            "the service was created with the template default for `strict-updates`."
        ),
    )


Q22 = (
    "plan Q22 and the APL variable request (`experiments/name-handling/apl-source-variable-geometry/f5-questions.md`, "
    "rows Simple and Nested table): what variable shape does an APL `string` field and a `table` produce in the "
    "implementation, and how is the `iapp` helper library included?"
)


@case
def iapp_apl_variable_shapes(
    title="iApp implementation: APL field and table variable shapes",
):
    pres = "section basic {\n  string addr\n}\nsection ssl {\n  table members {\n    string port\n    string host\n  }\n}\n"
    body = lab.probe_body(
        [
            ("globals", "lsort [info globals *__*]"),
            (
                "simple-forms",
                "list [catch {set ::basic__addr} a] $a [catch {set basic__addr} b] $b [catch {set {:::basic__addr}} c] $c",
            ),
            (
                "table-var",
                "list [info exists ::ssl__members] [catch {set ::ssl__members} t] $t",
            ),
            (
                "table-type",
                "list [array exists ::ssl__members] [llength $::ssl__members]",
            ),
            (
                "table-port",
                "list [info exists ::ssl__members__port] [catch {set ::ssl__members__port} p] $p",
            ),
            (
                "iapp-pkg",
                "list [catch {package present iapp} v] $v [llength [info commands ::iapp::*]]",
            ),
            ("macro_definition", "string length $::macro_definition"),
        ]
    )
    r = lab.run_iapp(
        body,
        presentation=pres,
        create_args=(
            "variables add { basic__addr { value ROOT } } "
            'tables add { ssl__members { column-names { port host } rows { { row { 443 h1 } } { row { 8443 "h 2" } } } } }'
        ),
    )
    return (
        r,
        Q22,
        (
            "The presentation declares one string field and one two-column table; the service supplies `ROOT` and two "
            "rows, the second with a space in a cell. The values were supplied on the `tmsh create sys application "
            "service` command line (shown in the `CREATE` line), not through the browser form."
        ),
    )


@case
def iapp_return_shapes(
    title="iApp implementation: return shapes of the `tmsh::get_*` commands",
):
    body = lab.probe_body(
        [
            ("argv", "list $tmsh::argc $tmsh::argv"),
            ("get_config", "tmsh::get_config ltm pool /Common/bnc_q23"),
            (
                "get_name",
                "tmsh::get_name [lindex [tmsh::get_config ltm pool /Common/bnc_q23] 0]",
            ),
            (
                "field_names",
                "tmsh::get_field_names value [lindex [tmsh::get_config ltm pool /Common/bnc_q23] 0]",
            ),
            (
                "description",
                "tmsh::get_field_value [lindex [tmsh::get_config ltm pool /Common/bnc_q23] 0] description",
            ),
            (
                "members",
                "tmsh::get_field_value [lindex [tmsh::get_config ltm pool /Common/bnc_q23] 0] members",
            ),
            ("relative-from-app-folder", "tmsh::get_config ltm pool bnc_q23"),
        ]
    )
    lab.bigip(
        'tmsh -q create ltm pool /Common/bnc_q23 members add { 192.0.2.11:80 192.0.2.12:8080 } description "two words"'
    )
    r = lab.run_iapp(body)
    r["cleanup"] = (r.get("cleanup") or []) + lab.delete(
        ("ltm pool", "/Common/bnc_q23")
    )
    return (
        r,
        Q23,
        (
            "The same pool as the `cli script` case was created first (`members add { 192.0.2.11:80 192.0.2.12:8080 } "
            'description "two words"`). The implementation runs in `/Common/bnc_aq_svc.app`.'
        ),
    )


QP = (
    "plan Q12 follow-up: `package names` in a `cli script` lists only `Tcl`, while iApp and iCall have about 40 packages from "
    "`/usr/share/compat-tcl8.4`. Can a `cli script` load them by sourcing the index or extending `auto_path`?"
)


@case
def cli_package_index(title="`cli script`: loading the bundled packages"):
    body = lab.probe_body(
        [
            ("auto_path", "set ::auto_path"),
            ("require-before", "list [catch {package require uri} r] $r"),
            ("unknown-handler", "package unknown"),
            (
                "pkgIndex-files",
                "lsort [glob -nocomplain /usr/share/compat-tcl8.4/*/pkgIndex.tcl]",
            ),
            (
                "source-uri-index",
                "set dir /usr/share/compat-tcl8.4/uri; list [catch {source $dir/pkgIndex.tcl} r] $r",
            ),
            (
                "require-after-index",
                "list [catch {package require uri} r] $r [catch {uri::split http://h/p?q} s] $s",
            ),
            (
                "tclPkgUnknown",
                "list [catch {package unknown tclPkgUnknown; package require base64} r] $r",
            ),
            ("names-after", "llength [package names]"),
        ]
    )
    return (
        lab.run_cli(body),
        QP,
        "Each step runs in order in the same `cli script` run.",
    )


Q24b = (
    "plan Q24 follow-up: `tmsh mv ltm pool` refused when a rule names the pool and rewrote a virtual server's default "
    "pool. What does it do when the only references are a data-group value naming the pool and an LTM policy action "
    "forwarding to it?"
)


@case
def mv_pool_datagroup_policy(
    title="`tmsh mv ltm pool` with a data-group value and a policy action naming the pool",
):
    objs = [
        ("ltm policy", "/Common/bnc_q24pol"),
        ("ltm policy", "/Common/Drafts/bnc_q24pol"),
        ("ltm data-group internal", "/Common/bnc_q24dg"),
        ("ltm pool", "/Common/bnc_q24"),
        ("ltm pool", "/Common/bnc_q24b"),
        ("ltm node", "/Common/192.0.2.13"),
    ]
    lab.require_absent(*objs[:5])
    setup = [
        "tmsh -q create ltm pool /Common/bnc_q24 members add { 192.0.2.13:80 }",
        "tmsh -q create ltm data-group internal /Common/bnc_q24dg type string records add { k { data /Common/bnc_q24 } }",
        (
            "tmsh -q create ltm policy /Common/Drafts/bnc_q24pol strategy first-match requires add { http } controls add { forwarding } "
            "rules add { r1 { actions add { 0 { forward select pool /Common/bnc_q24 } } } }"
        ),
        "tmsh -q publish ltm policy /Common/Drafts/bnc_q24pol",
    ]
    out = []
    try:
        for c in setup:
            out.append(
                f"SETUP $ {c}\n" + lab.bigip(c + " 2>&1; echo rc=$?").stdout.rstrip()
            )
        for c in (
            "tmsh -q list sys db mcpd.mvenabled value",
            "tmsh -q modify sys db mcpd.mvenabled value true",
            "tmsh -q mv ltm pool /Common/bnc_q24 /Common/bnc_q24b",
            "tmsh -q list ltm policy /Common/bnc_q24pol rules",
            "tmsh -q delete ltm policy /Common/bnc_q24pol",
            "tmsh -q mv ltm pool /Common/bnc_q24 /Common/bnc_q24b",
            "tmsh -q list ltm pool /Common/bnc_q24 /Common/bnc_q24b one-line",
            "tmsh -q list ltm data-group internal /Common/bnc_q24dg records",
        ):
            out.append(
                f"APPLIANCE $ {c}\n"
                + lab.bigip(c + " 2>&1; echo rc=$?").stdout.rstrip()
            )
    finally:
        out.append(
            "APPLIANCE $ tmsh -q modify sys db mcpd.mvenabled value false\n"
            + lab.bigip(
                "tmsh -q modify sys db mcpd.mvenabled value false 2>&1; tmsh -q list sys db mcpd.mvenabled value"
            ).stdout.rstrip()
        )
        cl = lab.delete(*objs)
    return (
        {
            "context": "cli",
            "script": "\n".join(setup) + "\n",
            "extra": out,
            "cleanup": cl,
        },
        Q24b,
        "Shell commands, not Tcl.",
    )


def main() -> int:
    runs = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
    for name in sys.argv[1:] or list(CASES):
        r, q, a = CASES[name]()
        r.update(question=q, assumptions=a, title=CASES[name].__defaults__[0])
        # Pool members create nodes; remove the TEST-NET nodes the cases made.
        r["cleanup"] = (r.get("cleanup") or []) + lab.delete(
            *[("ltm node", f"/Common/192.0.2.{n}") for n in range(10, 15)]
        )
        (runs / f"tmsh-{name}.json").write_text(json.dumps(r, indent=1))
        print("==", name)
        for k in ("load", "run_rc", "run_out"):
            if r.get(k):
                print(" ", k, r[k])
        for l in (
            (r.get("stdout") or r.get("log") or [])
            + r.get("extra", [])
            + (r.get("cleanup") or [])
        ):
            print("  ", l[:400])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
