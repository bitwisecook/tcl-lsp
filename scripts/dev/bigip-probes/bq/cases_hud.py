# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""HUD-chain and connection-lifecycle probes (bigip-name-checks items 31, 34-41; plan Q16, Q17, Q26, Q31-Q35)."""

from __future__ import annotations

V = "http://192.168.9.24:19912"
C = "curl -sS -m5 -w ' HTTP=%{http_code}\\n'"
ONE = [f"{C} {V}/x"]
KEEP = [f"{C} {V}/one {V}/two"]
RA, RB = "/Common/bnc_ra", "/Common/bnc_rb"

CASES: list[dict] = []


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


Q31 = (
    "plan Q31 and bigip-name-checks item 34: with two iRules on one virtual server, in what order do "
    "equal-priority handlers for the same event run? F5 documents rule-list order; `tcl_bigip::hud_chain`, "
    "the `irule-hud` skill and `tcl-irule-test`'s `fire_event` need to know whether the tie-break is the "
    "virtual server's rule list or load order."
)
for prio, order in (
    ("", (RA, RB)),
    ("", (RB, RA)),
    (" priority 600", (RA, RB)),
    (" priority 600", (RB, RA)),
):
    tag = "BNC34"
    rules = {
        RA: f'when HTTP_REQUEST{prio} {{ log local0. "BNC34|a" }}',
        RB: f'when HTTP_REQUEST{prio} {{ log local0. "BNC34|b" }}',
    }
    slug = f"hud-equal-priority-order-{'p600' if prio else 'default'}-{'ab' if order[0] == RA else 'ba'}"
    case(
        slug,
        f"Equal-priority handlers in two rules: {'priority 600' if prio else 'default priority'}, "
        f"rule list `{' '.join(n.split('_')[-1] for n in order)}`",
        Q31,
        rules,
        tag=tag,
        attach_rules=list(order),
        assumptions="Both rules are always loaded in the order `bnc_ra`, `bnc_rb`; only the virtual server's rule list changes.",
    )

case(
    "hud-two-handlers-one-rule-default",
    "Two `HTTP_REQUEST` handlers at the default priority in one rule",
    "plan Q32 and bigip-name-checks item 35: does the rule loader accept two `when` handlers for the same "
    "event at the same priority in one rule, and if so in what order do they run? `irule-hud` must either "
    "report such a pair as a load error or order it by source position.",
    {
        RA: 'when HTTP_REQUEST { log local0. "BNC35|1" }\nwhen HTTP_REQUEST { log local0. "BNC35|2" }'
    },
    tag="BNC35",
)
case(
    "hud-two-handlers-one-rule-p600",
    "Two `HTTP_REQUEST priority 600` handlers in one rule",
    "plan Q32 and bigip-name-checks item 35, the explicit-priority variant of the default-priority case.",
    {
        RA: 'when HTTP_REQUEST priority 600 { log local0. "BNC35|1" }\nwhen HTTP_REQUEST priority 600 { log local0. "BNC35|2" }'
    },
    tag="BNC35",
)

case(
    "hud-connection-variables-across-rules-keepalive",
    "Connection variables shared between rules and kept across keep-alive requests",
    "plan Q17 (keep-alive half) and Q31, bigip-name-checks item 36: is a plain variable set in one rule's "
    "`CLIENT_ACCEPTED` visible to another rule's `HTTP_REQUEST`, is a value set in `HTTP_REQUEST` visible "
    "in the first rule's `HTTP_RESPONSE`, and does it survive to the next request on the same connection? "
    "The iRules prompt and `tcl-irule-test` model one shared connection frame.",
    {
        RA: 'when CLIENT_ACCEPTED { set bnq36 a }\nwhen HTTP_RESPONSE { log local0. "BNC36|resp|$bnq36" }',
        RB: 'when HTTP_REQUEST { log local0. "BNC36|req|[HTTP::uri]|[info exists bnq36]|[expr {[info exists bnq36] ? $bnq36 : {}}]"; set bnq36 b[HTTP::uri] }',
    },
    traffic=KEEP,
    tag="BNC36",
)

case(
    "hud-return-ends-handler",
    "What `return` ends in a handler",
    "plan Q33 and bigip-name-checks item 37: does `return` end only its own handler, so that a later "
    "handler of the same rule and handlers of other rules still run and the request is still load "
    "balanced?",
    {
        RA: 'when HTTP_REQUEST priority 100 { log local0. "BNC37|a1"; return; log local0. "BNC37|a2" }\nwhen HTTP_REQUEST priority 200 { log local0. "BNC37|a3" }',
        RB: 'when HTTP_REQUEST priority 300 { log local0. "BNC37|b" }',
    },
    tag="BNC37",
)

case(
    "hud-respond-then-later-rule",
    "A later rule's handler after `HTTP::respond`",
    "plan Q33 and bigip-name-checks item 38 (a): after one rule answers with `HTTP::respond`, does a "
    "later-priority handler in another rule run, what does `HTTP::has_responded` report there, and what "
    "does a second `HTTP::respond` do? The client outcome shows which response wins.",
    {
        RA: 'when HTTP_REQUEST priority 100 { HTTP::respond 200 content a; log local0. "BNC38|a" }',
        RB: 'when HTTP_REQUEST priority 300 { log local0. "BNC38|b|[HTTP::has_responded]"; set r [catch {HTTP::respond 200 content b} e]; log local0. "BNC38|b2|$r|$e" }',
    },
    tag="BNC38",
)
case(
    "hud-respond-event-disable-all",
    "`event disable all` after `HTTP::respond`, with a later rule",
    "plan Q16 and Q31, bigip-name-checks item 38 (b): does `event disable all` in one rule stop another "
    "rule's later handler for the same event, and what does the client receive?",
    {
        RA: 'when HTTP_REQUEST priority 100 { HTTP::respond 200 content a; event disable all; log local0. "BNC38|a"; return }',
        RB: 'when HTTP_REQUEST priority 300 { log local0. "BNC38|b|[HTTP::has_responded]"; HTTP::respond 200 content b }\nwhen HTTP_RESPONSE { log local0. "BNC38|resp" }\nwhen CLIENT_CLOSED { log local0. "BNC38|closed" }',
    },
    tag="BNC38",
)

case(
    "hud-uncaught-error",
    "An uncaught error in a handler",
    "plan Q26 (uncaught half) and bigip-name-checks item 39: after an uncaught `error` in one rule's "
    "handler, what does the client see, do later handlers in other rules run, and does `CLIENT_CLOSED` still "
    "fire? `tcl-irule-test` needs this for its error edge.",
    {
        RA: 'when HTTP_REQUEST priority 100 { log local0. "BNC39|a"; error bnq39 }',
        RB: 'when HTTP_REQUEST priority 300 { log local0. "BNC39|b" }\nwhen HTTP_RESPONSE { log local0. "BNC39|resp" }\nwhen CLIENT_CLOSED { log local0. "BNC39|closed" }',
    },
    tag="BNC39",
)

case(
    "hud-proc-upvar-frame",
    "Which frame a called proc's `upvar 1` reaches",
    "plan Q34 and bigip-name-checks item 40: does `upvar 1` in a proc `call`ed from an event handler reach "
    "the handler's (connection) variables, does a proc local vanish on return, what `info level` does the "
    "proc see, and where does the same call from `RULE_INIT` write?",
    {
        RA: "proc bnq40p {} { upvar 1 bnq40v v; set v set-by-proc; set bnq40local 1; return [info level] }\n"
        "when RULE_INIT { call bnq40p }\n"
        'when CLIENT_ACCEPTED { log local0. "BNC40|ca|[info exists bnq40v]|[info exists ::bnq40v]" }\n'
        'when HTTP_REQUEST { set lvl [call bnq40p]; log local0. "BNC40|req|$bnq40v|[info exists bnq40local]|$lvl" }'
    },
    tag="BNC40",
)

case(
    "hud-command-outside-event-client-accepted",
    "`HTTP::uri` in `CLIENT_ACCEPTED`",
    "plan Q35 and bigip-name-checks item 41 (b): is an HTTP command used in an event where it is not "
    "available a load error or a run-time error?",
    {
        RA: 'when CLIENT_ACCEPTED { set r [catch {HTTP::uri} e]; log local0. "BNC41|ca|$r|$e" }'
    },
    tag="BNC41",
)
case(
    "hud-http-rule-on-tcp-only-virtual",
    "An `HTTP_REQUEST` rule attached to a virtual server without an HTTP profile",
    "plan Q35 and bigip-name-checks item 41 (a): is attaching a rule with an HTTP event to a virtual "
    "server that lacks the HTTP profile refused, and with what message?",
    {RA: 'when HTTP_REQUEST { log local0. "BNC41|[HTTP::uri]" }'},
    profiles="tcp {}",
    tag="BNC41",
)

Q16 = (
    "plan Q16: what does `{cmd}` in `HTTP_REQUEST` end? Which later handlers (same rule, other rule, "
    "`HTTP_RESPONSE`, `CLIENT_CLOSED`) run, and what does the client see? The registry says "
    "`DropsConnection` for `discard`, while the simulator keeps the connection open."
)
for cmd in ("drop", "discard", "reject"):
    case(
        f"hud-{cmd}-in-http-request",
        f"`{cmd}` in `HTTP_REQUEST`, with later handlers",
        Q16.format(cmd=cmd),
        {
            RA: f'when HTTP_REQUEST priority 100 {{ log local0. "BNC16|{cmd}|a1"; {cmd}; log local0. "BNC16|{cmd}|a2" }}\n'
            f'when HTTP_REQUEST priority 200 {{ log local0. "BNC16|{cmd}|a3" }}',
            RB: f'when HTTP_REQUEST priority 300 {{ log local0. "BNC16|{cmd}|b" }}\n'
            f'when HTTP_RESPONSE {{ log local0. "BNC16|{cmd}|resp" }}\n'
            f'when CLIENT_CLOSED {{ log local0. "BNC16|{cmd}|closed" }}',
        },
        tag="BNC16",
    )

Q31D = (
    "bigip-name-checks section 6 item 31 and plan Q16/Q31: what does `event … disable` touch? The registry "
    "records its side effects as `Unknown`; if every connection completes and only the named events stop "
    "firing, the effect is event control and gets its own target."
)
case(
    "event-disable-current-with-second-rule",
    "`event disable` in one rule, a second rule on the same event",
    Q31D,
    {
        RA: 'when HTTP_REQUEST { event disable; log local0. "BNC31|after" }',
        RB: 'when HTTP_REQUEST priority 600 { log local0. "BNC31|second" }',
    },
    traffic=KEEP,
    tag="BNC31",
)
case(
    "event-disable-named-response",
    "`event HTTP_RESPONSE disable`",
    Q31D,
    {
        RA: 'when HTTP_REQUEST { log local0. "BNC31|req|[HTTP::uri]"; event HTTP_RESPONSE disable }\nwhen HTTP_RESPONSE { log local0. "BNC31|response" }'
    },
    traffic=KEEP,
    tag="BNC31",
)
case(
    "event-disable-all-client-accepted",
    "`event disable all` in `CLIENT_ACCEPTED`",
    Q31D,
    {
        RA: 'when CLIENT_ACCEPTED { event disable all }\nwhen HTTP_REQUEST { log local0. "BNC31|request" }',
        RB: 'when HTTP_REQUEST { log local0. "BNC31|other-rule-request" }',
    },
    traffic=KEEP,
    tag="BNC31",
)

Q17 = (
    "plan Q17: which per-request settings persist across keep-alive requests on one client connection? "
    "The first request selects with `{what}`; the second request does nothing. The backend echoes the "
    "request it received, so the client output shows where each request went and which headers arrived."
)
case(
    "lifetime-header-insert-keepalive",
    "`HTTP::header insert` on the first of two keep-alive requests",
    Q17.format(what="HTTP::header insert")
    + " Also: is an inserted header visible to `HTTP::header` in `HTTP_REQUEST_SEND`?",
    {
        RA: 'when HTTP_REQUEST { if {[HTTP::uri] eq "/one"} { HTTP::header insert X-Bnc17 inserted } }\n'
        'when HTTP_REQUEST_SEND { log local0. "BNC17|send|[clientside {HTTP::uri}]|[clientside {HTTP::header value X-Bnc17}]" }'
    },
    traffic=KEEP,
    tag="BNC17",
)
case(
    "lifetime-header-insert-keepalive-oneconnect",
    "`HTTP::header insert` across keep-alive, with OneConnect",
    Q17.format(what="HTTP::header insert")
    + " This variant adds the `oneconnect` profile.",
    {
        RA: 'when HTTP_REQUEST { if {[HTTP::uri] eq "/one"} { HTTP::header insert X-Bnc17 inserted } }\n'
        'when HTTP_REQUEST_SEND { log local0. "BNC17|send|[clientside {HTTP::uri}]|[clientside {HTTP::header value X-Bnc17}]" }'
    },
    traffic=KEEP,
    profiles="tcp {} http {} oneconnect {}",
    tag="BNC17",
)

PRIO = (
    "bigip-name-checks section 6 item 18 (f): the accepted literal priority spellings `010`, `+10` and `0xA`, "
    "and the file-level form. Which effective priority results? A marker handler at the spelling under test runs "
    "with control handlers at priorities 7, 9 and 11 in another rule; the order distinguishes 8 (octal) from 10."
)
CTRL = (
    'when HTTP_REQUEST priority 7 { log local0. "BNC18o|c7" }\nwhen HTTP_REQUEST priority 9 { log local0. "BNC18o|c9" }\n'
    'when HTTP_REQUEST priority 11 { log local0. "BNC18o|c11" }'
)
for spelling in ("010", "+10", "0xA", "10"):
    safe = spelling.replace("+", "plus")
    case(
        f"priority-order-event-{safe}",
        f"Effective order of `when HTTP_REQUEST priority {spelling}`",
        PRIO,
        {
            RA: f'when HTTP_REQUEST priority {spelling} {{ log local0. "BNC18o|marker-{spelling}" }}',
            RB: CTRL,
        },
        tag="BNC18o",
    )
    case(
        f"priority-order-file-{safe}",
        f"Effective order of file-level `priority {spelling}`",
        PRIO,
        {
            RA: f'priority {spelling}\nwhen HTTP_REQUEST {{ log local0. "BNC18o|marker-{spelling}" }}',
            RB: CTRL,
        },
        tag="BNC18o",
    )
