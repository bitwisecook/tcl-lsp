# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""experiments/name-handling/f5/requests/xc-translation-source-owners-20261014.md, one rule per case."""

from __future__ import annotations

V = "http://192.168.9.24:19912"
C = "curl -sS -m5 -w ' HTTP=%{http_code}\\n'"
RA, RB = "/Common/bnc_ra", "/Common/bnc_rb"
CASES: list[dict] = []
SRC = "`experiments/name-handling/f5/requests/xc-translation-source-owners-20261014.md`"


def case(slug, title, question, rules, traffic=None, **kw):
    CASES.append(
        dict(
            slug=slug,
            title=title,
            question=question,
            rules=rules,
            traffic=traffic or [f"{C} {V}/probe/Path"],
            **kw,
        )
    )


QH = (
    SRC
    + ", Command heads and replacement: is the command head `{h}` dispatched to the same `HTTP::path` getter as "
    "`[HTTP::path]` in TMM? Configuration acceptance and traffic-time result are recorded separately. The XC "
    "translator's source owners need to know which spellings name the getter."
)
for key, head in (
    ("plain", "HTTP::path"),
    ("quoted", '"HTTP::path"'),
    ("braced", "{HTTP::path}"),
    ("escaped", "HTTP\\x3a\\x3apath"),
    ("rooted", "::HTTP::path"),
):
    case(
        f"xc-head-{key}",
        f"XC: command head `{head}`",
        QH.format(h=head),
        {
            RA: f'when HTTP_REQUEST {{ set c [catch {{set v [{head}]}} r]; log local0. "BNCxc|head-{key}|$c|$r"; HTTP::respond 200 content "head-{key} $c $r" }}'
        },
        tag="BNCxc",
        pool=False,
    )

QP = (
    SRC
    + ", Command heads and replacement: is declaring `proc HTTP::path {{}} {{return /replacement}}` accepted, where is "
    "it published, and does a later getter call reach it? Variant: {v}."
)
case(
    "xc-proc-replacement-top-level",
    "XC: `proc HTTP::path` at the top level of a rule",
    QP.format(v="defined at the top level, before the `HTTP_REQUEST` handler"),
    {
        RA: 'proc HTTP::path {} { return /replacement }\nwhen HTTP_REQUEST { log local0. "BNCxc|toplevel|[HTTP::path]|[call HTTP::path]"; HTTP::respond 200 content ok }'
    },
    tag="BNCxc",
    pool=False,
)
case(
    "xc-proc-replacement-rule-init",
    "XC: `proc HTTP::path` created in `RULE_INIT` from a variable",
    QP.format(
        v="created at run time in `RULE_INIT` from a variable (a literal `proc` in a `when` body is refused at load)"
    ),
    {
        RA: 'when RULE_INIT { set d {proc ::HTTP::path {} { return /replacement }}; set c [catch {uplevel #0 $d} r]; log local0. "BNCxc|ri-define|$c|$r" }\n'
        'when HTTP_REQUEST { set h HTTP::path; log local0. "BNCxc|ri-after|[HTTP::path]|[$h]|[info commands ::HTTP::path]"; HTTP::respond 200 content ok }'
    },
    tag="BNCxc",
    pool=False,
)
case(
    "xc-proc-replacement-in-request",
    "XC: `proc HTTP::path` created inside `HTTP_REQUEST` before a getter",
    QP.format(
        v="created inside `HTTP_REQUEST` from a variable, followed by literal and computed getter calls"
    ),
    {
        RA: "when HTTP_REQUEST { set before [HTTP::path]; set d {proc ::HTTP::path {} { return /replacement }}; set c [catch {uplevel #0 $d} r]; "
        'set h HTTP::path; log local0. "BNCxc|req-define|$c|$r|before=$before|after=[HTTP::path]|computed=[$h]"; HTTP::respond 200 content ok }'
    },
    tag="BNCxc",
    pool=False,
)

QW = (
    SRC
    + ", Wrapper and original operand semantics: what does `{s}` produce under the same HTTP request?"
)
for key, script in (
    ("tolower", "string tolower [HTTP::path]"),
    ("braced-subcommand", "string {tolower} [HTTP::path]"),
    ("literal-data", "string tolower {[HTTP::path]}"),
    ("extra-arg", "HTTP::path extra"),
    ("two-commands", "set x [HTTP::path; HTTP::method]"),
):
    case(
        f"xc-wrapper-{key}",
        f"XC: `{script}`",
        QW.format(s=script),
        {
            RA: f'when HTTP_REQUEST {{ set c [catch {{{script}}} r]; log local0. "BNCxc|wrap-{key}|$c|$r"; HTTP::respond 200 content "wrap-{key} $c $r" }}'
        },
        tag="BNCxc",
        pool=False,
    )

QS = (
    SRC
    + ", `switch` subject: with subject `{s}`, which arm is selected? Distinguishable arm outputs show whether the "
    "subject substituted."
)
for key, subj in (
    ("bracket", "[HTTP::path]"),
    ("quoted", '"[HTTP::path]"'),
    ("braced", "{[HTTP::path]}"),
):
    case(
        f"xc-switch-{key}",
        f"XC: `switch` subject `{subj}`",
        QS.format(s=subj),
        {
            RA: f'when HTTP_REQUEST {{ switch -- {subj} {{ /probe/Path {{ set a path-arm }} {{[HTTP::path]}} {{ set a literal-arm }} default {{ set a default-arm }} }}; log local0. "BNCxc|switch-{key}|$a"; HTTP::respond 200 content "switch-{key} $a" }}'
        },
        tag="BNCxc",
        pool=False,
    )

QN = (
    SRC
    + ", Nested namespace and source availability: can an iRule procedure call the HTTP getters when invoked from "
    "`HTTP_REQUEST`, from `RULE_INIT`, and from `CLIENT_ACCEPTED`, and what namespace and level does it run in?"
)
case(
    "xc-proc-getter-contexts",
    "XC: an iRule proc calling `HTTP::path` and `HTTP::method` from three events",
    QN,
    {
        RA: "proc bnq_get {} { set ns namespace; return [list [$ns current] [info level] [catch {HTTP::path} p] $p [catch {HTTP::method} m] $m] }\n"
        'when RULE_INIT { log local0. "BNCxc|proc-ri|[call bnq_get]" }\n'
        'when CLIENT_ACCEPTED { log local0. "BNCxc|proc-ca|[call bnq_get]" }\n'
        'when HTTP_REQUEST { log local0. "BNCxc|proc-req|[call bnq_get]"; HTTP::respond 200 content ok }'
    },
    tag="BNCxc",
    pool=False,
)
case(
    "xc-proc-getter-no-http-profile",
    "XC: an iRule proc calling `HTTP::path` on a virtual server without HTTP",
    QN
    + " Variant: the virtual server has only the `tcp` profile and the proc is called from `CLIENT_ACCEPTED`.",
    {
        RA: "proc bnq_get {} { return [list [catch {HTTP::path} p] $p [catch {HTTP::host} h] $h] }\n"
        'when CLIENT_ACCEPTED { log local0. "BNCxc|proc-nohttp|[call bnq_get]"; TCP::respond "done\\n"; TCP::close }'
    },
    traffic=[
        f"printf 'GET /probe/Path HTTP/1.1\\r\\nHost: h\\r\\n\\r\\n' | nc -w3 192.168.9.24 19912"
    ],
    tag="BNCxc",
    pool=False,
    profiles="tcp {}",
)

DG = (
    "ltm data-group internal /Common/bnc_xcdg {\n records {\n  GET { data method }\n  192.168.9.80 { data addr }\n"
    '  "[HTTP::method]" { data literal }\n }\n type string\n}\n'
    "ltm data-group internal /Common/bnc_xcdg_HTTP_method {\n records { GET { data named } }\n type string\n}\n"
)
case(
    "xc-class-operands",
    "XC: `class match` operands that are getters, literals and getter-like group names",
    SRC
    + ", Class operands: with one string data group, compare `class match [HTTP::method] equals g`, `class match "
    "[IP::client_addr] equals g`, a literal `{[HTTP::method]}` operand, and a group whose name contains `HTTP::method`.",
    {
        RA: "when HTTP_REQUEST {\nforeach {l s} {getter {class match [HTTP::method] equals bnc_xcdg} addr {class match [IP::client_addr] equals bnc_xcdg} "
        "literal {class match {[HTTP::method]} equals bnc_xcdg} lookup {class lookup {[HTTP::method]} bnc_xcdg} named {class match [HTTP::method] equals bnc_xcdg_HTTP_method}} {\n"
        'set c [catch {eval $s} r]; log local0. "BNCxc|class-$l|$c|$r"\n}\nHTTP::respond 200 content ok\n}'
    },
    tag="BNCxc",
    pool=False,
    extra_conf=DG,
    assumptions="A data group named `bnc_xcdg_HTTP::method` was refused by the tmsh "
    'configuration parser (`the "create" command does not accept wildcard configuration identifiers`), so the getter-like '
    "group is named `bnc_xcdg_HTTP_method`.",
    extra_objects=(
        ("ltm data-group internal", "/Common/bnc_xcdg"),
        ("ltm data-group internal", "/Common/bnc_xcdg_HTTP_method"),
    ),
)

case(
    "xc-proc-getter-events-only",
    "XC: an iRule proc calling the HTTP getters from `CLIENT_ACCEPTED` and `HTTP_REQUEST`",
    QN
    + " Variant: without the `RULE_INIT` caller, whose presence made the attach fail with a cmd/event/profile requirement.",
    {
        RA: "proc bnq_get {} { set ns namespace; return [list [$ns current] [info level] [catch {HTTP::path} p] $p [catch {HTTP::method} m] $m] }\n"
        'when CLIENT_ACCEPTED { log local0. "BNCxc|proc-ca|[call bnq_get]" }\n'
        'when HTTP_REQUEST { log local0. "BNCxc|proc-req|[call bnq_get]"; HTTP::respond 200 content ok }'
    },
    tag="BNCxc",
    pool=False,
)
DG2 = "ltm data-group internal /Common/bnc_xcdg {\n records {\n  GET { data method }\n  192.168.9.80 { data addr }\n }\n type string\n}\n"
case(
    "xc-class-operands-plain",
    "XC: `class match` operands that are getters and literals",
    SRC
    + ", Class operands: `class match [HTTP::method] equals g`, `class match [IP::client_addr] equals g`, and a literal "
    "`{[HTTP::method]}` operand, against a group holding `GET` and the client address.",
    {
        RA: "when HTTP_REQUEST {\nforeach {l s} {getter {class match [HTTP::method] equals bnc_xcdg} addr {class match [IP::client_addr] equals bnc_xcdg} "
        'literal {class match {[HTTP::method]} equals bnc_xcdg}} {\nset c [catch {eval $s} r]; log local0. "BNCxc|class-$l|$c|$r"\n}\nHTTP::respond 200 content ok\n}'
    },
    tag="BNCxc",
    pool=False,
    extra_conf=DG2,
    extra_objects=(("ltm data-group internal", "/Common/bnc_xcdg"),),
    assumptions="Data-group records whose key is the literal `[HTTP::method]`, and a group named `bnc_xcdg_HTTP::method`, were "
    "both refused by the tmsh configuration parser in the `xc-class-operands` run, so this run uses only plain keys.",
)
