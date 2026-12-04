# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""bigip-name-checks section 6: items 16 (taint colours), 20-28 (test-scrub TS-02 .. TS-10)."""

from __future__ import annotations

V = "http://192.168.9.24:19912"
C = "curl -sS -m5 -w ' HTTP=%{http_code}\\n'"
RA, RB = "/Common/bnc_ra", "/Common/bnc_rb"
CASES: list[dict] = []


def case(slug, title, question, rules, traffic, assumptions="", **kw):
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


DG = (
    "ltm data-group internal /Common/bnc_dg {\n records {\n  abc { data one }\n  /x { data two }\n  -dash { data three }\n }\n"
    " type string\n}\n"
)
case(
    "ts02-class-match-operators",
    "TS-02: `class match` operators and `--`",
    "bigip-name-checks section 6 item 20 (TS-02), test `live_session_class_match_honours_every_operator`: what does "
    "`class match` return for each operator against a string data group, and does `--` end the option scan for a "
    "value that begins with `-`?",
    {
        RA: "when HTTP_REQUEST {\nforeach v {abc ab xabc /x/y -dash} {\nset out {}\n"
        'foreach op {equals starts_with ends_with contains} { lappend out "$op=[catch {class match $v $op bnc_dg} r]:$r" }\n'
        'lappend out "dashdash=[catch {class match -- $v equals bnc_dg} r]:$r"\n'
        'regsub -all {[\\r\\n]+} [join $out |] { / } out\nlog local0. "BNCts02|$v|$out"\n}\nHTTP::respond 200 content ok\n}'
    },
    [f"{C} {V}/x"],
    tag="BNCts02",
    pool=False,
    extra_conf=DG,
    extra_objects=(("ltm data-group internal", "/Common/bnc_dg"),),
    assumptions="The data group `/Common/bnc_dg` (type string) holds `abc`, `/x` and `-dash`; it was created in the same "
    "merge as the rule (shown in the script) and deleted afterwards.",
)

case(
    "ts03-request-lifecycle",
    "TS-03: `reject`, `HTTP::respond` then `pool`, and plain `pool`",
    "bigip-name-checks section 6 item 21 (TS-03), tests `live_session_drives_the_request_lifecycle` and others: `/r` "
    "should reset, `/h` answer 200 `ok` with the `pool` after it having no effect, `/x` be balanced to the pool.",
    {
        RA: 'when HTTP_REQUEST { if {[HTTP::uri] eq "/r"} { reject } elseif {[HTTP::uri] eq "/h"} { HTTP::respond 200 content ok; pool /Common/bnc_pool; log local0. "BNCts03|h|after-pool" } else { pool /Common/bnc_pool } }\n'
        'when HTTP_REQUEST_SEND { log local0. "BNCts03|send|[clientside {HTTP::uri}]|[LB::server pool]" }'
    },
    [f"{C} {V}/r", f"{C} {V}/h", f"{C} {V}/x"],
    tag="BNCts03",
    assumptions="`api_pool` of the check is `/Common/bnc_pool` here; each request is its own connection.",
)

case(
    "ts05-lengths-and-maths",
    "TS-05: string lengths and maths per TMM",
    "bigip-name-checks section 6 item 23 (TS-05), tests `measured_counted_lengths_keep_dynamic_bytes_and_literal_strings_separate_from_host` "
    "and `authored_functions_keep_independent_worker_random_and_precision_contexts`: `string length` of a 4-byte literal "
    "and of built byte strings, `abs(077)`, `sqrt(2)`, on every TMM.",
    {
        RA: "when RULE_INIT {\nset b1 [binary format H* f09f9880]\nset b2 [binary format H* c3a9]\n"
        'log local0. "BNCts05|tmm[TMM::cmp_unit]|[string length "😀"]|[string length $b1]|[string length $b2]|[string length $b1$b2]|[expr {abs(077)}]"\nset s {expr {sqrt(2)}}\nset c [catch {eval $s} r]\nlog local0. "BNCts05|tmm[TMM::cmp_unit]|sqrt-runtime|$c|$r"\n}'
    },
    [],
    tag="BNCts05",
    attach=False,
    pool=False,
    profiles=None,
    assumptions="Run in `RULE_INIT` on all TMMs; the rule is not attached. The 2- and 3-byte literals the check mentions "
    "cannot appear in rule source on this release (they are refused at load), so the byte strings are built with `binary format`. "
    'A first version with a literal `expr {sqrt(2)}` was refused at load (`unknown math function "sqrt"`); here `sqrt` is '
    "evaluated from a variable at run time.",
)

case(
    "ts06-loader-modifiers-and-computed-head",
    "TS-06: `priority`/`timing` modifiers and a computed command head",
    "bigip-name-checks section 6 item 24 (TS-06): are `priority` and `timing` loader modifiers (not events), are the "
    "registered events exactly the `when` events, and is a computed command head accepted at load and failing at run time?",
    {
        RA: 'when HTTP_REQUEST priority 100 timing off { log local0. "BNCts06|req" }\n'
        'when CLIENT_ACCEPTED { set h bnq_ts06_no_such_command; set c [catch {$h arg} r]; log local0. "BNCts06|computed|$c|$r" }'
    },
    [f"{C} {V}/x"],
    tag="BNCts06",
    extra_list=[
        "tmsh -q list ltm rule /Common/bnc_ra events",
        "tmsh -q show ltm rule /Common/bnc_ra field-fmt | grep -E 'event-type|ltm rule-event'",
    ],
)

case(
    "ts07-proc-named-like-event-traffic",
    "TS-07: a proc named `HTTP_RESPONSE` called from `HTTP_REQUEST`",
    "bigip-name-checks section 6 item 25 (TS-07): is `proc-ran` logged on each request, and is no response-event handler "
    "installed by the proc?",
    {
        RA: 'proc HTTP_RESPONSE {} { log local0. "BNCts07|proc-ran" }\nwhen HTTP_REQUEST { call HTTP_RESPONSE }'
    },
    [f"{C} {V}/x"],
    tag="BNCts07",
    extra_list=[
        "tmsh -q show ltm rule /Common/bnc_ra field-fmt | grep -E 'event-type|ltm rule-event'"
    ],
)

case(
    "ts09-quickfix-claims",
    "TS-09: the unencoded and encoded forms the quick fixes claim",
    'bigip-name-checks section 6 item 27 (TS-09): with `Host: "><b>x`, do the unencoded forms echo the raw value and the '
    "encoded ones not; does a CRLF in a header value split the header; is a `static::` write in `HTTP_REQUEST` visible "
    "per TMM only?",
    {
        RA: "proc bnq_html {s} { return [string map {& &amp; < &lt; > &gt; \\\" &quot; ' &#39;} $s] }\n"
        "when RULE_INIT { set static::bnq_debug 0 }\n"
        "when HTTP_REQUEST {\nswitch -- [HTTP::uri] {\n"
        '/raw { HTTP::respond 200 content "<h1>[HTTP::host]</h1>" }\n'
        '/enc { HTTP::respond 200 content "<h1>[call bnq_html [HTTP::host]]</h1>" }\n'
        '/redir { HTTP::redirect "http://x/[HTTP::host]" }\n'
        '/redir-enc { HTTP::redirect "http://x/[URI::encode [HTTP::host]]" }\n'
        '/crlf { HTTP::respond 200 content crlf X-T "a\\r\\nX-Injected: b" }\n'
        '/static { incr static::bnq_debug; HTTP::respond 200 content "tmm[TMM::cmp_unit] $static::bnq_debug" }\n'
        "}\n}"
    },
    [
        f"curl -sS -m5 -i -H 'Host: \"><b>x' {V}{p}"
        for p in ("/raw", "/enc", "/redir", "/redir-enc", "/crlf")
    ]
    + [f"for i in 1 2 3 4 5 6 7 8; do curl -sS -m5 {V}/static; echo; done"],
    tag="BNCts09",
    pool=False,
    assumptions="`curl -i` shows the response headers. The `/static` URI is requested eight times on separate connections.",
)

case(
    "ts10-payload-roundtrip-non-utf8",
    "TS-10: `HTTP::payload` round trip of non-UTF-8 bytes",
    "bigip-name-checks section 6 item 28 (TS-10): does `set p [HTTP::payload]; HTTP::payload replace 0 [string length $p] $p` "
    "change the bytes the server receives for a body of `\\xff\\xfe` and non-ASCII UTF-8? S110 warns that the round trip is lossy.",
    {
        RA: "when HTTP_REQUEST { HTTP::collect [HTTP::header Content-Length] }\n"
        'when HTTP_REQUEST_DATA { set p [HTTP::payload]; binary scan $p H* h; log local0. "BNCts10|[string length $p]|$h"; '
        'HTTP::payload replace 0 [string length $p] $p; binary scan [HTTP::payload] H* h2; log local0. "BNCts10|after|$h2"; HTTP::release }'
    },
    [
        "printf 'a\\xff\\xfe\\xc3\\xa9z' > /tmp/bnc_ts10.bin; curl -sS -m5 --data-binary @/tmp/bnc_ts10.bin "
        + V
        + "/p | od -An -c"
    ],
    tag="BNCts10",
    assumptions="The body is the bytes `61 ff fe c3 a9 7a`. The backend echoes the body it received decoded as Latin-1 "
    "(`backend /p body=...`); `od -c` shows the echoed bytes.",
)

case(
    "item16-taint-colours",
    "Item 16: the getter colours and sanitisers the taint checks trust",
    "bigip-name-checks section 6 item 16: do `HTML::encode`, `URI::encode`/`encode_component`/`escape`, `HTTP::uri`, "
    "`HTTP::path` (with and without `-normalized`), `IP::client_addr` and `TCP::client_port` produce the shapes the registry "
    "claims (`HTML_ESCAPED`, `URL_ENCODED`, `CRLF_FREE`, `PATH_PREFIXED`, `IP_ADDRESS`, `PORT`)? Does a request target of "
    "`//evil.example/x` or `/\\evil.example/x` pass through, making `HTTP::redirect [HTTP::uri]` protocol-relative?",
    {
        RA: "when HTTP_REQUEST {\nset hx [HTTP::header value X-T]\n"
        "foreach {l s} [list html {HTML::encode $hx} uenc {URI::encode [HTTP::query]} uencc {URI::encode_component [HTTP::query]} uesc {URI::escape [HTTP::query]} "
        "uri {HTTP::uri} path {HTTP::path} pathn {HTTP::path -normalized} cip {IP::client_addr} cport {TCP::client_port}] {\n"
        'set c [catch {eval $s} v]; binary scan $v H* h; log local0. "BNCi16|[HTTP::request_num]|$l|$c|$v|$h"\n}\n'
        "if {[HTTP::header exists X-Redirect]} { HTTP::redirect [HTTP::uri] }\n}"
    },
    [
        "{ printf '%s' 'GET /a%0d%0aX:%20y?q=<b>\"&'\\''%0d%0a HTTP/1.1'; printf '\\r\\nHost: h\\r\\nX-T: <script>\"&\\047\\r\\nConnection: close\\r\\n\\r\\n'; } | nc -w3 192.168.9.24 19912 | head -12"
    ]
    + [
        f"printf 'GET {t} HTTP/1.1\\r\\nHost: h\\r\\nX-T: <script>\"&\\047\\r\\nConnection: close\\r\\n\\r\\n' | nc -w3 192.168.9.24 19912 | head -12"
        for t in ("http://h/x", "*")
    ]
    + [
        f"printf 'GET {t} HTTP/1.1\\r\\nHost: h\\r\\nX-Redirect: 1\\r\\nConnection: close\\r\\n\\r\\n' | nc -w3 192.168.9.24 19912 | head -8"
        for t in ("//evil.example/x", "/\\\\evil.example/x")
    ],
    tag="BNCi16",
    assumptions="Raw requests are sent with `nc` so the request target is exactly as written; each is its own connection. "
    "Requests with `X-Redirect` run `HTTP::redirect [HTTP::uri]` and the response's `Location` is in the client output. "
    "`SSL::sni` and the IPv6/route-domain client are not covered (no client-ssl profile or IPv6 client in this lab).",
)

PPOOL = lambda port: (
    f"ltm pool /Common/bnc_ppool {{\n members {{ 192.168.9.80:{port} {{ address 192.168.9.80 }} }}\n monitor none\n}}\n"
)
MQ = (
    "printf '' > /var/tmp/bnc_mqtt.log; python3 /var/tmp/bnc_proto_peers.py mqtt-publish 192.168.9.24 19912 61fffec3a97a; "
    "sleep 1; cat /var/tmp/bnc_mqtt.log"
)
case(
    "ts10-mqtt-payload-roundtrip",
    "TS-10: `MQTT::payload` round trip of non-UTF-8 bytes",
    "bigip-name-checks section 6 item 28 (TS-10), test `mqtt_payload_roundtrip_fires_s110`: does reading `MQTT::payload` "
    "and writing it back with `MQTT::payload replace` change the bytes the broker receives? Does a bare read in the "
    "ingress event need `MQTT::collect` (the test expects IRULE1006 for it)?",
    {
        RA: 'when MQTT_CLIENT_INGRESS {\n  log local0. "BNCmq|type|[MQTT::type]"\n  if {[MQTT::type] eq "PUBLISH"} {\n'
        '    set c [catch {MQTT::payload} p]\n    if {$c == 0} { binary scan $p H* h; log local0. "BNCmq|read|$c|[string length $p]|$h"\n'
        '      set c2 [catch {MQTT::payload replace $p} r2]; binary scan [MQTT::payload] H* h2; log local0. "BNCmq|replaced|$c2|$r2|$h2"\n'
        '    } else { log local0. "BNCmq|read|$c|$p" }\n  }\n}'
    },
    [MQ],
    tag="BNCmq",
    pool=False,
    profiles="tcp {} mqtt {}",
    extra_conf=PPOOL(19915),
    extra_objects=(("ltm pool", "/Common/bnc_ppool"),),
    vs_extra=" pool /Common/bnc_ppool\n",
    assumptions="The client and the broker are `scripts/dev/bigip-probes/bq/proto_peers.py` on the traffic host: the client "
    "sends CONNECT, a QoS 0 PUBLISH on topic `t` with payload bytes `61 ff fe c3 a9 7a`, and DISCONNECT; the broker "
    "answers CONNACK and logs each PUBLISH payload in hexadecimal (the `PUBLISH topic=t payload=` line).",
)
DI = (
    "printf '' > /var/tmp/bnc_dia.log; python3 /var/tmp/bnc_proto_peers.py diameter-send 192.168.9.24 19912 61fffec3a97a; "
    "sleep 4; cat /var/tmp/bnc_dia.log"
)
case(
    "ts10-diameter-payload-roundtrip",
    "TS-10: `DIAMETER::payload` round trip of non-UTF-8 bytes",
    "bigip-name-checks section 6 item 28 (TS-10), test `diameter_payload_roundtrip_fires_s110_without_collect_warning`: does "
    "reading `DIAMETER::payload` and writing it back with `DIAMETER::payload replace` change the bytes the server receives, "
    "and is the payload readable in the ingress event with no collect?",
    {
        RA: 'when DIAMETER_INGRESS {\n  set c [catch {DIAMETER::payload} p]\n  if {$c == 0} { binary scan $p H* h; log local0. "BNCdi|read|$c|[string length $p]|$h"\n'
        '    set c2 [catch {DIAMETER::payload replace $p} r2]; binary scan [DIAMETER::payload] H* h2; log local0. "BNCdi|replaced|$c2|$r2|$h2"\n'
        '  } else { log local0. "BNCdi|read|$c|$p" }\n}'
    },
    [DI],
    tag="BNCdi",
    pool=False,
    profiles="tcp {} diameter {}",
    extra_conf=PPOOL(19916),
    extra_objects=(("ltm pool", "/Common/bnc_ppool"),),
    vs_extra=" pool /Common/bnc_ppool\n",
    assumptions="The client sends one Capabilities-Exchange-Request (version 1, command code 257, request flag) with "
    "Origin-Host, Origin-Realm, Host-IP-Address, Vendor-Id and Product-Name, plus User-Name (AVP 1) holding the bytes "
    "`61 ff fe c3 a9 7a`; the server records every byte it receives (`RECV` line). Uses the built-in `diameter` profile "
    "(not message routing). A first run with only the User-Name AVP was reset by the appliance before forwarding.",
)
case(
    "ts10-mqtt-payload-roundtrip-collect",
    "TS-10: `MQTT::payload` round trip after `MQTT::collect`",
    "bigip-name-checks section 6 item 28 (TS-10): the collected variant. Without `MQTT::collect` the ingress read returned "
    "empty; after `MQTT::collect` in `MQTT_CLIENT_INGRESS`, does the read in `MQTT_CLIENT_DATA` and `replace` keep the bytes?",
    {
        RA: 'when MQTT_CLIENT_INGRESS { if {[MQTT::type] eq "PUBLISH"} { MQTT::collect; log local0. "BNCmq|collect" } }\n'
        'when MQTT_CLIENT_DATA {\n  set c [catch {MQTT::payload} p]; binary scan $p H* h; log local0. "BNCmq|data-read|$c|[string length $p]|$h"\n'
        '  set c2 [catch {MQTT::payload replace $p} r2]; binary scan [MQTT::payload] H* h2; log local0. "BNCmq|data-replaced|$c2|$r2|$h2"\n'
        "  MQTT::release\n}"
    },
    [MQ],
    tag="BNCmq",
    pool=False,
    profiles="tcp {} mqtt {}",
    extra_conf=PPOOL(19915),
    extra_objects=(("ltm pool", "/Common/bnc_ppool"),),
    vs_extra=" pool /Common/bnc_ppool\n",
    assumptions="Same client and broker as the uncollected case.",
)
