# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Name checks 045/051/068 and plan Q13, Q17-Q19, Q26, Q28 probes."""

from __future__ import annotations

V = "http://192.168.9.24:19912"
C = "curl -sS -m5 -w ' HTTP=%{http_code}\\n'"
ONE = [f"{C} {V}/x"]
KEEP = [f"{C} {V}/one {V}/two"]
RA, RB = "/Common/bnc_ra", "/Common/bnc_rb"
CASES: list[dict] = []

HARNESS_RI = """when RULE_INIT {{
    set bnc_id {id}
    set bnc_obs {{
{obs}
    }}
    set bnc_w {{foreach n [namespace children :: ::bnq*] {{namespace delete $n}}; foreach c [info commands ::bnq*] {{rename $c {{}}}}; foreach v [info vars ::bnq*] {{catch {{unset $v}}}}}}
    catch {{uplevel #0 $bnc_w}}
    foreach {{bnc_l bnc_s}} $bnc_obs {{
        set bnc_rc [catch {{eval $bnc_s}} bnc_r]; regsub -all {{[\\r\\n]+}} $bnc_r {{ / }} bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }}
    catch {{uplevel #0 $bnc_w}}
}}"""


def case(slug, title, question, rules, traffic=ONE, assumptions="", **kw):
    CASES.append(
        dict(
            slug=slug,
            title=title,
            question=question,
            rules=rules,
            traffic=traffic,
            assumptions=assumptions,
            **kw,
        )
    )


def ri(slug, title, question, body, tag, assumptions="", **kw):
    CASES.append(
        dict(
            slug=slug,
            title=title,
            question=question,
            rules={RA: body},
            traffic=[],
            tag=tag,
            assumptions=assumptions
            or "The rule is not attached to a virtual server; `RULE_INIT` runs on every TMM when it loads.",
            attach=False,
            pool=False,
            profiles=None,
            **kw,
        )
    )


Q45 = (
    "bigip-name-checks BIGIP-NAME-045 and section 6 item 6: is a `proc` written at the top level of an iRule an "
    "ordinary Tcl command, and in which namespace? Can it be invoked without `call`, and does `call` see procs "
    "defined at run time? `docs/design/contracts/namespace-model.md` section 3 says a proc in rule `my_irule` "
    "becomes `::my_irule::my_helper`; the `call` spec and the workspace proc index are documented against that."
)
ri(
    "name-045-top-level-proc-home",
    "BIGIP-NAME-045: where a top-level iRule `proc` lives",
    Q45,
    "proc bnq45who {} { return [list [info level] [llength [info commands bnq45who]]] }\n"
    + HARNESS_RI.format(
        id="BIGIP-NAME-045",
        obs="""        viacall {call bnq45who}
        which   {list [namespace which -command bnq45who] [namespace which -command ::bnq45who] [namespace which -command ::bnc_ra::bnq45who]}
        listed  {list [info commands bnq45who] [info procs bnq45who] [info commands ::bnc_ra::*] [info procs ::bnc_ra::*]}
        nsex    {list [namespace exists ::bnc_ra] [namespace exists ::Common] [namespace exists ::Common::bnc_ra]}
        direct  {set h bnq45who; $h}
        qualdir {set h ::bnc_ra::bnq45who; $h}
        dyn     {set d {proc ::bnq45dyn {} {return DYN}}; uplevel #0 $d; set r [list [catch {call bnq45dyn} m] $m [catch {set h bnq45dyn; $h} m2] $m2]; rename ::bnq45dyn {}; set r}
        callq   {list [catch {call /Common/bnc_ra::bnq45who} m] $m [catch {call bnc_ra::bnq45who} m2] $m2}
        where   {list [catch {set h bnq45who; info body $h} m] [string length $m] [namespace current] [info level]}""",
    ),
    "BNC|BIGIP-NAME-045",
    assumptions="The check's rule is named `/Common/bnc_r45`; this run used `/Common/bnc_ra`, "
    "so the qualified names in `which`, `listed`, `nsex` and `qualdir` say `bnc_ra`. `callq` and `where` are extra "
    "observations. Global mode is not used: each script runs with `eval` in the `RULE_INIT` frame, as the check prints it.",
)

Q51 = (
    "bigip-name-checks BIGIP-NAME-051 and section 6 item 5: when evaluated from an event body (not through "
    "`uplevel #0`), does an unqualified `set` of a new variable inside `namespace eval` create a namespace "
    "variable? Tcl 8.4 creates it in the namespace; an earlier TMM measurement did not find it there. "
    "The `confound` line tests whether a pre-existing global explains that."
)
OBS51 = """        confound {list [info exists ::bnq51v] [info exists bnq51v] [info exists ::prefix] [info exists prefix]}
        create   {namespace eval ::bnq51 {set bnq51v 1}; list [info exists ::bnq51::bnq51v] [info exists ::bnq51v] [info exists bnq51v]}
        declared {namespace eval ::bnq51 {variable bnq51w 1}; list [info exists ::bnq51::bnq51w] [info exists bnq51w]}
        reread   {namespace eval ::bnq51 {list [info exists bnq51v] [catch {set bnq51v} m] $m}}
        vars     {list [info vars ::bnq51::*] [namespace eval ::bnq51 {namespace current}] [namespace eval ::bnq51 {info level}]}
        clean    {catch {unset bnq51v}; catch {unset ::bnq51v}; list}"""
ri(
    "name-051-namespace-eval-set-rule-init",
    "BIGIP-NAME-051: `namespace eval` plus `set` from `RULE_INIT`",
    Q51,
    HARNESS_RI.format(id="BIGIP-NAME-051", obs=OBS51),
    "BNC|BIGIP-NAME-051",
    assumptions="`vars` is an extra observation. Each script runs with `eval` in the `RULE_INIT` frame.",
)
case(
    "name-051-namespace-eval-set-http-request",
    "BIGIP-NAME-051: `namespace eval` plus `set` from `HTTP_REQUEST`",
    Q51,
    {
        RA: HARNESS_RI.format(id="BIGIP-NAME-051", obs=OBS51)
        .replace("when RULE_INIT {", "when HTTP_REQUEST {", 1)
        .replace(
            "    catch {uplevel #0 $bnc_w}\n}",
            "    catch {uplevel #0 $bnc_w}\n    HTTP::respond 200 content BNC51\n}",
        )
    },
    tag="BNC|BIGIP-NAME-051",
    assumptions="The §2.1 frame-mode traffic variant: the same observations in "
    "`HTTP_REQUEST`, answered by `HTTP::respond`.",
)

Q68 = (
    "bigip-name-checks BIGIP-NAME-068 and section 6 item 9: does TMM accept `HTTP::header NAME VALUE` (first word "
    "a header name, not a subcommand), and as what: a read, an insert, or an error? Is it refused at load or at "
    "run time, and does it raise after `HTTP::respond`? `irules_checks::tests::irule1201_http_after_respond_fires` "
    "waits on this; the registry describes no such form."
)
case(
    "name-068-header-name-value-harness",
    "BIGIP-NAME-068: `HTTP::header NAME VALUE`, scripts held in variables",
    Q68,
    {
        RA: """when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-068
    set bnc_obs {
        bare    {HTTP::header Host}
        pair    {HTTP::header X-Bnc one}
        seen    {HTTP::header exists X-Bnc}
        insert  {HTTP::header insert X-Bnc2 two}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\\r\\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
    set bnc_obs {
        after_pair   {HTTP::header X-Bnc3 three}
        after_insert {HTTP::header insert X-Bnc4 four}
        after_read   {HTTP::header value Host}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\\r\\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}"""
    },
    tag="BNC|BIGIP-NAME-068",
    pool=False,
)
case(
    "name-068-literal-pair",
    "BIGIP-NAME-068: literal `HTTP::header Cache-Control no-cache`",
    Q68,
    {
        RA: 'when HTTP_REQUEST { HTTP::header Cache-Control no-cache; log local0. "BNC68|lit1|[HTTP::header value Cache-Control]" }'
    },
    tag="BNC68",
    assumptions="A `log` line was added after the statement so a run is visible; the backend echo shows "
    "which request headers reached the server.",
)
case(
    "name-068-literal-after-respond",
    "BIGIP-NAME-068: literal `HTTP::header NAME VALUE` after `HTTP::respond`",
    Q68,
    {
        RA: 'when HTTP_REQUEST { HTTP::respond 200 content ok; HTTP::header Cache-Control no-cache; log local0. "BNC68|lit2|reached" }'
    },
    tag="BNC68",
    assumptions="A `log` line was added after the statement so a run is visible.",
)

Q18 = (
    "plan Q18: which profile kinds admit the HTTP events? A rule with `HTTP_REQUEST` is attached to a virtual "
    "server whose only HTTP-family profile is `{p}`. `tcl-bigip` maps them all to HTTP; `tcl_bigip::hud_chain` "
    "and BIGIP6038 type them as HTTP until answered."
)
for prof, conf in (
    ("http2", "tcp {} http2 {}"),
    ("http-compression", "tcp {} httpcompression {}"),
    ("web-acceleration", "tcp {} webacceleration {}"),
    ("http-proxy-connect", "tcp {} http-proxy-connect {}"),
    ("fasthttp", "fasthttp {}"),
):
    case(
        f"profile-kind-{prof}-alone",
        f"An `HTTP_REQUEST` rule on a virtual server with `{prof}` and no `http` profile",
        Q18.format(p=prof),
        {RA: 'when HTTP_REQUEST { log local0. "BNC18p|[HTTP::uri]" }'},
        profiles=conf,
        tag="BNC18p",
        assumptions=f"The profile list is `{conf}`; the names are the built-in parent profiles of each kind on 21.1.",
    )

case(
    "implicit-tcp-http-only",
    "A virtual server declared with `profiles { http }` and no transport profile",
    "plan Q19: does a TCP virtual server with `profiles { http }` and no transport profile get `tcp`? "
    "`validator.rs:715` assumes it does; `tcl_bigip::hud_chain` reports the assumption as `impliedFilters`.",
    {RA: 'when HTTP_REQUEST { log local0. "BNC19|[HTTP::uri]|[PROFILE::exists tcp]" }'},
    profiles="http {}",
    tag="BNC19",
    extra_list=["tmsh -q list ltm virtual /Common/bnc_vs profiles"],
)

Q26 = (
    "plan Q26: which `-errorcode` does a failing iRules command set, can a rule read `$::errorCode` after "
    "`catch`, and does `catch` stop an iRules command failure from aborting the rule? Each command is invoked "
    "through a variable so the loader does not check its arguments."
)
case(
    "errorcode-irules-commands",
    "`errorCode` and `errorInfo` after caught iRules command failures",
    Q26,
    {
        RA: """when HTTP_REQUEST {
    set cases {
        ip-addr {IP::addr not-an-address equals 1.2.3.4}
        class-missing {class match a equals bnq26_no_such_group}
        header-arity {HTTP::header}
        respond-twice {HTTP::respond 200 content a; HTTP::respond 200 content b}
        tcl-error {error bnq26msg}
        tcl-error-code {error bnq26msg {} {BNQ26 CODE}}
        unknown-cmd {bnq26_no_such_command}
        expr-divide {expr {1 / 0}}
    }
    foreach {l s} $cases {
        set ::errorCode NONE
        set c [catch {eval $s} r]
        regsub -all {[\\r\\n]+} $::errorInfo { / } ei
        log local0. "BNC26|$l|$c|$r|ec=$::errorCode|local=[info exists errorCode]|ei=[string range $ei 0 160]"
    }
    log local0. "BNC26|reached-end"
}"""
    },
    tag="BNC26",
    pool=False,
    assumptions="No pool: after `respond-twice` the request has been answered by `HTTP::respond`. "
    "`errorCode` is reset to `NONE` before each case so a stale value is visible.",
)

Q13 = (
    "plan Q13: in what order do the client- and server-side events fire for two keep-alive HTTP/1.1 requests on "
    "one client connection, with `HTTP::collect` on both sides, {oc}? Each handler logs a per-connection sequence "
    "number. The answer feeds the event-order model in the registry and `explain_flow`."
)
EVTS = [
    "CLIENT_ACCEPTED",
    "HTTP_REQUEST",
    "HTTP_REQUEST_DATA",
    "LB_SELECTED",
    "SERVER_CONNECTED",
    "HTTP_REQUEST_SEND",
    "HTTP_RESPONSE",
    "HTTP_RESPONSE_DATA",
    "HTTP_RESPONSE_RELEASE",
    "SERVER_CLOSED",
    "CLIENT_CLOSED",
]


def trace_rule():
    out = []
    for e in EVTS:
        body = f'incr bnq13n; log local0. "BNC13t|[IP::client_addr]:[TCP::client_port]|$bnq13n|{e}"'
        if e == "CLIENT_ACCEPTED":
            body = "set bnq13n 0; " + body
        if e == "HTTP_REQUEST":
            body += '; if {[HTTP::method] eq "POST"} { HTTP::collect [HTTP::header Content-Length] }'
        if e == "HTTP_REQUEST_DATA":
            body += "; HTTP::release"
        if e == "HTTP_RESPONSE":
            body += "; HTTP::collect [HTTP::header Content-Length]"
        if e == "HTTP_RESPONSE_DATA":
            body += "; HTTP::release"
        if e in (
            "SERVER_CONNECTED",
            "SERVER_CLOSED",
            "HTTP_REQUEST_SEND",
            "LB_SELECTED",
        ):
            body = body.replace("[IP::client_addr]:[TCP::client_port]", "server")
        out.append(f"when {e} {{ {body} }}")
    return "\n".join(out)


POST2 = [
    f"curl -sS -m8 -w ' HTTP=%{{http_code}}\\n' -d bodyone {V}/one --next -d bodytwo {V}/two"
]
case(
    "event-order-both-sides-collect",
    "Event order for two keep-alive POSTs with `HTTP::collect` on both sides",
    Q13.format(oc="without OneConnect"),
    {RA: trace_rule()},
    traffic=POST2,
    tag="BNC13t",
)
case(
    "event-order-both-sides-collect-oneconnect",
    "Event order for two keep-alive POSTs with `HTTP::collect`, OneConnect",
    Q13.format(oc="with the `oneconnect` profile"),
    {RA: trace_rule()},
    traffic=POST2,
    tag="BNC13t",
    profiles="tcp {} http {} oneconnect {}",
)

Q17P = (
    "plan Q17: does a `pool` selection made on the first of two keep-alive requests persist to the second request "
    "on the same client connection, {oc}? The first request selects `/Common/bnc_pool2`; the second does nothing. "
    "`HTTP_REQUEST_SEND` logs `LB::server pool` for each request."
)
POOL2 = "ltm pool /Common/bnc_pool2 {\n members { 192.168.9.80:19913 { address 192.168.9.80 } }\n monitor none\n}\n"
for oc, prof in (
    ("without OneConnect", "tcp {} http {}"),
    ("with the `oneconnect` profile", "tcp {} http {} oneconnect {}"),
):
    case(
        "lifetime-pool-keepalive" + ("-oneconnect" if "one" in prof else ""),
        "`pool` chosen on the first of two keep-alive requests"
        + (", OneConnect" if "one" in prof else ""),
        Q17P.format(oc=oc),
        {
            RA: 'when HTTP_REQUEST { if {[HTTP::uri] eq "/one"} { pool /Common/bnc_pool2 } ; log local0. "BNC17p|req|[HTTP::uri]|[LB::server pool]" }\n'
            'when HTTP_REQUEST_SEND { log local0. "BNC17p|send|[clientside {HTTP::uri}]|[LB::server pool]" }'
        },
        traffic=KEEP,
        tag="BNC17p",
        profiles=prof,
        extra_conf=POOL2,
        extra_objects=(("ltm pool", "/Common/bnc_pool2"),),
    )

case(
    "string-length-header-astral",
    "Character counts of a UTF-8 request header value in TMM",
    "plan Q28 (TMM half) and bigip-name-checks section 6 item 11 (issue #2151): TMM has no `encoding` command and "
    "refuses a rule whose source holds a 4-byte UTF-8 literal, so the astral character arrives as a request header "
    "value. What do `string length`, `string bytelength` and `scan %c` report for `😀` (F0 9F 98 80), `é` and `中`?",
    {
        RA: "when HTTP_REQUEST {\nforeach h {X-A X-B X-C} {\nset v [HTTP::header value $h]\nscan [string index $v 0] %c f\n"
        'binary scan $v H* hex\nlog local0. "BNC28h|$h|[string length $v]|[string bytelength $v]|$f|$hex"\n}\nHTTP::respond 200 content ok\n}'
    },
    traffic=[f"{C} -H 'X-A: 😀' -H 'X-B: é' -H 'X-C: 中' {V}/x"],
    tag="BNC28h",
    pool=False,
)
for label, lit in (
    ("bmp-3-byte", "中"),
    ("astral-4-byte", "😀"),
    ("latin-2-byte", "é"),
):
    ri(
        f"source-literal-utf8-braced-{label}",
        f"Rule loader: a braced {label.replace('-', ' ')} UTF-8 literal in a rule",
        "plan Q28: the quoted 2- and 3-byte UTF-8 literals were refused with `braces are required around the expression`; "
        "is the braced form accepted?",
        f'when RULE_INIT {{ set s {{{lit}}}; log local0. "BNC28b|{label}|[string length $s]|[string bytelength $s]" }}',
        "BNC28b",
    )
    ri(
        f"source-literal-utf8-{label}",
        f"Rule loader: a {label.replace('-', ' ')} UTF-8 literal in a rule",
        "plan Q28: a rule whose source held 2-, 3- and 4-byte UTF-8 literals was refused with `braces are required "
        "around the expression`. Which UTF-8 literal widths does the rule loader accept, and what do `string length` and "
        "`string bytelength` report for an accepted literal?",
        f'when RULE_INIT {{ set s "{lit}"; log local0. "BNC28s|{label}|[string length $s]|[string bytelength $s]" }}',
        "BNC28s",
    )
for label, lit in (
    ("latin-2-byte", "é"),
    ("bmp-3-byte", "中"),
    ("astral-4-byte", "😀"),
):
    ri(
        f"source-literal-utf8-rest-{label}",
        f"Rule loader through REST: a {label.replace('-', ' ')} UTF-8 literal",
        "plan Q28: the tmsh-loaded rule with a 2- or 3-byte UTF-8 literal was refused with `braces are required around "
        "the expression` while a 4-byte literal loaded. Does mcpd's rule loader give the same answer when the "
        "definition arrives through iControl REST, without the tmsh configuration parser?",
        f'when RULE_INIT {{ set s "{lit}"; log local0. "BNC28r|{label}|[string length $s]|[string bytelength $s]" }}',
        "BNC28r",
        via="rest",
        assumptions="Created with an iControl REST `POST /mgmt/tm/ltm/rule` (`apiAnonymous`) on the appliance's "
        "local port; `REST <status>` is the HTTP status and message. The bytes sent are the UTF-8 encoding shown.",
    )
