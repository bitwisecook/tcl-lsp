# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Leftover 21.x cells: handler priorities in one rule, drop/discard server side, persistence steering, SNI after
the handshake."""

from __future__ import annotations

V = "http://192.168.9.24:19912"
C = "curl -sS -m5 -w ' HTTP=%{http_code}\\n'"
RA, RB = "/Common/bnc_ra", "/Common/bnc_rb"
CASES: list[dict] = []


def case(slug, title, question, rules, traffic=None, **kw):
    CASES.append(
        dict(
            slug=slug,
            title=title,
            question=question,
            rules=rules,
            traffic=traffic or [f"{C} {V}/x"],
            **kw,
        )
    )


case(
    "hud-two-handlers-one-rule-different-priorities",
    "Two `HTTP_REQUEST` handlers at different priorities in one rule",
    "plan Q32 follow-up: the loader refuses two handlers for one event at one priority (`Duplicate event`). Does it accept "
    "two handlers for the same event at different priorities in one rule, and in which order do they run?",
    {
        RA: 'when HTTP_REQUEST priority 200 { log local0. "BNC32p|p200" }\nwhen HTTP_REQUEST priority 100 { log local0. "BNC32p|p100" }'
    },
    tag="BNC32p",
)
case(
    "hud-two-handlers-one-rule-default-and-explicit",
    "`HTTP_REQUEST` at the default priority and at `priority 500` in one rule",
    "plan Q32 follow-up: the default priority is 500. Is an explicit `priority 500` beside a default-priority handler a "
    "duplicate?",
    {
        RA: 'when HTTP_REQUEST { log local0. "BNC32p|default" }\nwhen HTTP_REQUEST priority 500 { log local0. "BNC32p|p500" }'
    },
    tag="BNC32p",
)

QS = (
    "plan Q16 follow-up: what does `{cmd}` do in a server-side event? Each rule logs the later handlers; the client "
    "outcome and reset cause show what ended."
)
for cmd in ("drop", "discard"):
    for ev in ("HTTP_RESPONSE", "SERVER_CONNECTED"):
        case(
            f"server-side-{cmd}-in-{ev.lower().replace('_', '-')}",
            f"`{cmd}` in `{ev}`",
            QS.format(cmd=cmd),
            {
                RA: f'when {ev} priority 100 {{ log local0. "BNCss|{cmd}|{ev}|a1"; {cmd}; log local0. "BNCss|{cmd}|{ev}|a2" }}\n'
                f'when {ev} priority 200 {{ log local0. "BNCss|{cmd}|{ev}|a3" }}\n'
                f'when HTTP_RESPONSE_RELEASE {{ log local0. "BNCss|{cmd}|{ev}|release" }}\n'
                f'when SERVER_CLOSED {{ log local0. "BNCss|{cmd}|{ev}|server-closed" }}\n'
                f'when CLIENT_CLOSED {{ log local0. "BNCss|{cmd}|{ev}|client-closed" }}'
            },
            tag="BNCss",
        )

PP = (
    "ltm pool /Common/bnc_pool2m {\n members {\n  192.168.9.80:19913 { address 192.168.9.80 }\n"
    "  192.168.9.80:19914 { address 192.168.9.80 }\n }\n monitor none\n load-balancing-mode round-robin\n}\n"
)
case(
    "lifetime-persist-steering-two-members",
    "Q17: does a `persist uie` record steer later requests with two pool members?",
    "plan Q17, persist half: with two pool members and round robin, does `persist uie K` on every request send repeated "
    "requests to one member, and does a request without the `persist` call (on a new connection) follow round robin? "
    "Keep-alive requests on one connection are also sent with and without the call on the second.",
    {
        RA: 'when HTTP_REQUEST { if {[HTTP::uri] starts_with "/p"} { persist uie bnqk17s 60 } }\n'
        'when LB_SELECTED { log local0. "BNC17s|[HTTP::uri]|[LB::server port]" }'
    },
    traffic=[
        f"for i in 1 2 3 4 5 6; do curl -s -m3 {V}/p$i | cut -c1-14; done",
        f"for i in 1 2 3 4; do curl -s -m3 {V}/n$i | cut -c1-14; done",
        f"curl -s -m3 {V}/p-keep {V}/n-keep | cut -c1-14",
    ],
    tag="BNC17s",
    pool=False,
    extra_conf=PP,
    extra_objects=(("ltm pool", "/Common/bnc_pool2m"),),
    vs_extra=" pool /Common/bnc_pool2m\n persist { universal { default yes } }\n",
)

case(
    "item16-ssl-sni-name-after-handshake",
    "Item 16: `SSL::sni name` in each client-SSL event of a completed handshake",
    "bigip-name-checks section 6 item 16 follow-up: `SSL::sni name` returned empty in `CLIENTSSL_CLIENTHELLO`. Is it "
    "populated in `CLIENTSSL_HANDSHAKE` or `HTTP_REQUEST` once a handshake completes with a server name?",
    {
        RA: 'when CLIENTSSL_CLIENTHELLO { log local0. "BNCsn|hello|[SSL::sni name]|[SSL::extensions exists -type 0]" }\n'
        'when CLIENTSSL_HANDSHAKE { log local0. "BNCsn|handshake|[SSL::sni name]" }\n'
        'when HTTP_REQUEST { log local0. "BNCsn|request|[SSL::sni name]|[HTTP::host]"; HTTP::respond 200 content ok }'
    },
    traffic=[
        "curl -sk -m5 --resolve sni.example:19912:192.168.9.24 https://sni.example:19912/x -w ' HTTP=%{http_code}\\n'"
    ],
    tag="BNCsn",
    pool=False,
    profiles="tcp {} clientssl { context clientside } http {}",
)

case(
    "lifetime-persist-steering-pinned",
    "Q17: a `persist uie` record created on the second member steers later requests",
    "plan Q17, persist half (unambiguous variant): round robin restarts at the first member on each TMM, so the previous run "
    "could not show steering. Here the first request picks the second member explicitly (`pool … member … 19914`) and creates "
    "the `uie` record; later requests only call `persist uie` with the same key. Do they go to :19914 on every TMM?",
    {
        RA: 'when HTTP_REQUEST {\n  if {[HTTP::uri] eq "/seed"} { pool /Common/bnc_pool2m member 192.168.9.80 19914 }\n'
        '  persist uie bnqk17p 120\n}\nwhen LB_SELECTED { log local0. "BNC17q|tmm[TMM::cmp_unit]|[HTTP::uri]|[LB::server port]|lookup=[persist lookup uie bnqk17p]" }\n'
        'when HTTP_RESPONSE { log local0. "BNC17q|resp|lookup=[persist lookup uie bnqk17p]" }'
    },
    traffic=[
        f"curl -s -m3 {V}/seed | cut -c1-16",
        f"for i in 1 2 3 4 5 6 7 8; do curl -s -m3 {V}/after$i | cut -c1-16; done",
    ],
    tag="BNC17q",
    pool=False,
    extra_conf=PP,
    extra_objects=(("ltm pool", "/Common/bnc_pool2m"),),
    vs_extra=" pool /Common/bnc_pool2m\n persist { universal { default yes } }\n",
)
case(
    "item16-ssl-sni-name-configured-server-name",
    "Item 16: `SSL::sni name` with a client-SSL profile that sets `server-name`",
    "bigip-name-checks section 6 item 16 follow-up: `SSL::sni name` was empty although the client sent a server name. Does it "
    "report the profile's configured `server-name` instead of the client's?",
    {
        RA: 'when CLIENTSSL_CLIENTHELLO { log local0. "BNCsm|hello|[SSL::sni name]" }\n'
        'when HTTP_REQUEST { log local0. "BNCsm|request|[SSL::sni name]|[HTTP::host]"; HTTP::respond 200 content ok }'
    },
    traffic=[
        "curl -sk -m5 --resolve sni.example:19912:192.168.9.24 https://sni.example:19912/x -w ' HTTP=%{http_code}\\n'"
    ],
    tag="BNCsm",
    pool=False,
    profiles="tcp {} bnc_cssl { context clientside } http {}",
    extra_conf="ltm profile client-ssl /Common/bnc_cssl {\n defaults-from /Common/clientssl\n server-name configured.example\n}\n",
    extra_objects=(("ltm profile client-ssl", "/Common/bnc_cssl"),),
)
