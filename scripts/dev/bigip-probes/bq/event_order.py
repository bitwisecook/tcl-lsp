#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Measure which iRule events a virtual server's profile stack admits and fires, and in what order.

For each stack (a set of virtual-server profiles, a pool, client traffic and optional extra Tcl per event):

1. Attach check. For every event the 21.1 rule loader accepts (`evidence/bigip/irule-event-set-21.1.md`, less
   RULE_INIT), a one-handler rule plus the virtual server is checked with `tmsh load sys config merge … verify` in
   one tmsh process. Exit 0 = the attach would be accepted; otherwise the `01071912` message names the profile the
   event needs. Nothing is created by this step.
2. Run. One rule with a handler for every attach-accepted event is created and attached. Each handler first logs
   `TAG|stack|EVENT|clicks|cid|seq|local-port|client-port|tmm` where `clicks` is `[clock clicks]`,
   `cid` a per-connection id (the clicks of the first handler that ran on that connection's variable frame), `seq` a
   per-connection counter, `local-port` the first of `TCP::local_port`/`UDP::local_port` that answers in that event
   (the virtual's port on the client side, an ephemeral SNAT port on the server side), `client-port` likewise for
   `*::client_port`; both are called through a variable so the loader does not check their event context and a
   wrong-side call is caught at run time. Then the stack's extra Tcl for that event runs (collect/release, respond,
   reject…). Traffic is sent `repeats` times; each repeat's log lines are kept separately.

Shared objects (pools, profiles) are created by `setup` and removed by `teardown`; peers on the traffic host are
started by `setup` (`event_order_peers.py`, ports 19980-19988). Everything is named `bnc4_*` by default
(`--prefix`), the virtual listens on 19970 (`--port`), and log lines carry the tag `BNCo4`.

Usage:
  event_order.py setup
  event_order.py run STACK [STACK…] [--repeats 3] [--no-attach-check]
  event_order.py list
  event_order.py teardown
  event_order.py merge OUT.json        fold the per-stack run files into one results file
"""

from __future__ import annotations

import argparse
import io
import json
import os
import re
import tarfile
import time

import lab

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
RUNS = os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs") + "/event-order"
P = os.environ.get("BQ_EO_PREFIX", "bnc4_")
TAG = os.environ.get("BQ_EO_TAG", "BNCo4")
VPORT = int(os.environ.get("BQ_EO_PORT", "19970"))
C = lab.CLIENT_ADDR
VIP = lab.VIP
PEERS = f"/var/tmp/{P}eo_peers.py"


def accepted_events() -> list[str]:
    with open(
        os.path.join(ROOT, "evidence/bigip/irule-event-set-21.1.md")
    ) as _file_stream:
        txt = _file_stream.read()
    return [
        e
        for e in txt.split("Accepted:")[1].split("```text")[1].split("```")[0].split()
        if e != "RULE_INIT"
    ]


# ---- shared objects ----------------------------------------------------------------------------------------------


def pool(name, port, members=True, monitor="none"):
    m = f" members {{ {C}:{port} {{ address {C} }} }}\n" if members else ""
    return f"ltm pool /Common/{P}{name} {{\n{m} monitor {monitor}\n}}\n"


SETUP = [
    pool("p_http", 19980),
    pool("p_https", 19981),
    pool("p_ws", 19982),
    pool("p_udp", 19983),
    pool("p_sipu", 19984),
    pool("p_sipt", 19985),
    pool("p_mqtt", 19986),
    pool("p_dia", 19987),
    pool("p_dns", 19988),
    pool("p_dead", 19989),
    pool("p_empty", 0, members=False),
    f"ltm profile client-ssl /Common/{P}cssl2 {{\n defaults-from /Common/clientssl\n renegotiation disabled\n}}\n",
    f"ltm profile stream /Common/{P}stream {{\n defaults-from /Common/stream\n source backend\n target BACKEND\n}}\n",
    (
        f"ltm html-rule tag-raise-event /Common/{P}hr_tag {{\n match {{ tag-name a }}\n}}\n"
        f"ltm html-rule comment-raise-event /Common/{P}hr_cmt {{ }}\n"
        f"ltm profile html /Common/{P}html {{\n defaults-from /Common/html\n content-detection enabled\n"
        f" content-selection {{ text/html }}\n rules {{ /Common/{P}hr_tag /Common/{P}hr_cmt }}\n}}\n"
    ),
    (
        f"ltm profile rewrite /Common/{P}rw {{\n defaults-from /Common/rewrite-uri-translation\n"
        f" uri-rules {{ {P}u1 {{ type both client {{ host {VIP} path /front/ scheme http }}"
        f" server {{ host {C} path /back/ scheme http }} }} }}\n}}\n"
    ),
    (
        f"ltm profile request-log /Common/{P}reqlog {{\n defaults-from /Common/request-log\n request-logging enabled\n"
        f' request-log-pool /Common/{P}p_udp\n request-log-protocol mds-udp\n request-log-template "bnc4 req $CLIENT_IP"\n'
        f" response-logging enabled\n response-log-pool /Common/{P}p_udp\n response-log-protocol mds-udp\n"
        f' response-log-template "bnc4 resp $HTTP_STATCODE"\n}}\n'
    ),
    f"ltm profile dns /Common/{P}dns {{\n defaults-from /Common/dns\n enable-gtm no\n}}\n",
    f"security bot-defense profile /Common/{P}bd {{ }}\n",
]
SETUP_OBJECTS = [
    *[
        ("ltm pool", f"/Common/{P}{n}")
        for n in (
            "p_http",
            "p_https",
            "p_ws",
            "p_udp",
            "p_sipu",
            "p_sipt",
            "p_mqtt",
            "p_dia",
            "p_dns",
            "p_dead",
            "p_empty",
        )
    ],
    ("ltm profile client-ssl", f"/Common/{P}cssl2"),
    ("ltm profile stream", f"/Common/{P}stream"),
    ("ltm profile html", f"/Common/{P}html"),
    ("ltm html-rule tag-raise-event", f"/Common/{P}hr_tag"),
    ("ltm html-rule comment-raise-event", f"/Common/{P}hr_cmt"),
    ("ltm profile rewrite", f"/Common/{P}rw"),
    ("ltm profile request-log", f"/Common/{P}reqlog"),
    ("ltm profile dns", f"/Common/{P}dns"),
    ("security bot-defense profile", f"/Common/{P}bd"),
]
PEER_CMDS = [
    "http 19980",
    f"https 19981 /var/tmp/{P}eo.crt /var/tmp/{P}eo.key",
    "ws 19982",
    "udp-echo 19983",
    "sip-udp 19984",
    "sip-tcp 19985",
    "mqtt-broker 19986",
    "diameter 19987",
    "dns 19988",
]

# ---- stacks ------------------------------------------------------------------------------------------------------

V = f"{VIP}:{VPORT}"
CURL = "curl -sS -m8 -o /dev/null -w '%{http_code}\\n'"
TWO = f"{CURL} http://{V}/one --next -m8 -o /dev/null -w '%{{http_code}}\\n' http://{V}/two"
TCP_COLLECT = {
    "CLIENT_ACCEPTED": "TCP::collect",
    "CLIENT_DATA": "TCP::release",
    "SERVER_CONNECTED": "TCP::collect",
    "SERVER_DATA": "TCP::release",
}
HTTP_COLLECT = {
    "HTTP_REQUEST": 'if {[HTTP::method] eq "POST"} { HTTP::collect [HTTP::header Content-Length] }',
    "HTTP_REQUEST_DATA": "HTTP::release",
    "HTTP_RESPONSE": "HTTP::collect [HTTP::header Content-Length]",
    "HTTP_RESPONSE_DATA": "HTTP::release",
}
SSL_COLLECT = {
    "CLIENTSSL_HANDSHAKE": "SSL::collect",
    "CLIENTSSL_DATA": "SSL::release",
    "SERVERSSL_HANDSHAKE": "SSL::collect",
    "SERVERSSL_DATA": "SSL::release",
}


def S(
    profiles,
    traffic,
    pool="p_http",
    proto="tcp",
    extra=None,
    wait=3,
    note="",
    vs_extra="",
    setup=(),
    objects=(),
    rules=None,
):
    traffic = traffic if isinstance(traffic, list) else [traffic]
    # curl resets per-transfer options at --next: repeat -k (and --http2) for the second transfer
    traffic = [
        t.replace(
            "--next -m8 ", "--next -m8 -k " + ("--http2 " if "--http2" in t else "")
        )
        if "https://" in t
        else t
        for t in traffic
    ]
    return {
        "profiles": profiles,
        "traffic": traffic,
        "pool": pool,
        "proto": proto,
        "extra": extra or {},
        "wait": wait,
        "note": note,
        "vs_extra": vs_extra,
        "setup": list(setup),
        "objects": list(objects),
        "rules": rules,
    }


PY = f"python3 {PEERS}"
STACKS = {
    "fastl4": S(
        "fastL4 {}", TWO, note="two GETs on one connection through a fastL4 virtual"
    ),
    "tcp": S("tcp {}", TWO, note="plain TCP proxy; the HTTP backend answers both GETs"),
    "tcp-collect": S(
        "tcp {}",
        TWO,
        extra=TCP_COLLECT,
        note="TCP::collect on both sides, released in *_DATA",
    ),
    "udp": S(
        "udp {}",
        f"echo bnc4 | nc -u -w2 {VIP} {VPORT}",
        pool="p_udp",
        proto="udp",
        note="one datagram to a UDP echo server",
    ),
    "tcp-http": S("tcp {} http {}", TWO, note="two keep-alive GETs"),
    "tcp-http-post-collect": S(
        "tcp {} http {}",
        f"{CURL} -d bodyone http://{V}/one --next -m8 -o /dev/null -w '%{{http_code}}\\n' -d bodytwo http://{V}/two",
        extra=HTTP_COLLECT,
        note="two keep-alive POSTs, HTTP::collect on both sides",
    ),
    "tcp-http-respond": S(
        "tcp {} http {}",
        TWO,
        extra={"HTTP_REQUEST": 'HTTP::respond 200 content "bnc4 respond"'},
        note="HTTP::respond from HTTP_REQUEST",
    ),
    "tcp-http-reject": S(
        "tcp {} http {}",
        TWO,
        extra={"HTTP_REQUEST": "reject"},
        note="reject in HTTP_REQUEST",
    ),
    "tcp-http-drop": S(
        "tcp {} http {}",
        TWO,
        extra={"HTTP_REQUEST": "drop"},
        note="drop in HTTP_REQUEST",
    ),
    "tcp-http-lbfail-empty": S(
        "tcp {} http {}", TWO, pool="p_empty", note="pool with no members"
    ),
    "tcp-http-lbfail-refused": S(
        "tcp {} http {}",
        TWO,
        pool="p_dead",
        note="pool member port with no listener (server sends RST)",
    ),
    "tcp-http-client-rst": S(
        "tcp {} http {}",
        f"{PY} rst-mid {VIP} {VPORT}",
        note="client sends half a request header, then RST",
    ),
    "tcp-http-server-close": S(
        "tcp {} http {}",
        f"{CURL} http://{V}/close --next -m8 -o /dev/null -w '%{{http_code}}\\n' http://{V}/two",
        note="server answers /close with Connection: close and closes, then a second GET",
    ),
    "tcp-http-server-abort": S(
        "tcp {} http {}",
        f"{CURL} http://{V}/abort",
        note="server closes without answering",
    ),
    "tcp-clientssl-http": S(
        "tcp {} clientssl { context clientside } http {}",
        TWO.replace("http://", "https://").replace("curl -sS", "curl -ksS"),
        note="TLS to the virtual, plain HTTP to the server",
    ),
    "tcp-clientssl-http-serverssl": S(
        "tcp {} clientssl { context clientside } serverssl { context serverside } http {}",
        TWO.replace("http://", "https://").replace("curl -sS", "curl -ksS"),
        pool="p_https",
        note="TLS on both sides",
    ),
    "tcp-clientssl-serverssl-collect": S(
        "tcp {} clientssl { context clientside } serverssl { context serverside } http {}",
        TWO.replace("http://", "https://").replace("curl -sS", "curl -ksS"),
        pool="p_https",
        extra=SSL_COLLECT,
        note="TLS on both sides, SSL::collect after each handshake",
    ),
    "tcp-http-oneconnect": S(
        "tcp {} http {} oneconnect {}", TWO, note="two keep-alive GETs with OneConnect"
    ),
    "http2": S(
        f"tcp {{}} /Common/{P}cssl2 {{ context clientside }} http {{}} http2 {{ context clientside }}",
        f"curl -ksS -m8 --http2 -o /dev/null -w '%{{http_code}} %{{http_version}}\\n' https://{V}/one "
        f"--next -m8 -o /dev/null -w '%{{http_code}} %{{http_version}}\\n' https://{V}/two",
        note="HTTP/2 over TLS (ALPN h2), two streams on one connection, HTTP/1.1 to the server",
    ),
    "websocket": S(
        "tcp {} http {} websocket {}",
        f"{PY} ws-client {VIP} {VPORT}",
        pool="p_ws",
        note="Upgrade, one client text frame, the echo, a close frame",
    ),
    "stream": S(
        f"tcp {{}} http {{}} /Common/{P}stream {{}}",
        TWO,
        note="stream profile replacing 'backend' with 'BACKEND' in the response",
    ),
    "html": S(
        f"tcp {{}} http {{}} /Common/{P}html {{}}",
        TWO,
        note="html profile with a tag-raise-event rule for <a> and a comment-raise-event rule",
    ),
    "rewrite": S(
        f"tcp {{}} http {{}} /Common/{P}rw {{}}",
        f"{CURL} http://{V}/front/one --next -m8 -o /dev/null -w '%{{http_code}}\\n' http://{V}/front/two",
        note="rewrite profile in uri-translation mode (/front/ -> /back/)",
    ),
    "request-log": S(
        f"tcp {{}} http {{}} /Common/{P}reqlog {{}}",
        TWO,
        note="request-log profile logging requests and responses to a UDP pool",
    ),
    "sip-udp": S(
        "udp {} sip {}",
        f"{PY} sip-client-udp {VIP} {VPORT}",
        pool="p_sipu",
        proto="udp",
        note="one SIP OPTIONS over UDP, answered 200 OK",
    ),
    "sip-tcp": S(
        "tcp {} sip {}",
        f"{PY} sip-client-tcp {VIP} {VPORT}",
        pool="p_sipt",
        note="one SIP OPTIONS over TCP, answered 200 OK",
    ),
    "mqtt": S(
        "tcp {} mqtt {}",
        f"{PY} mqtt-client {VIP} {VPORT}",
        pool="p_mqtt",
        note="CONNECT, PUBLISH QoS1, PINGREQ, DISCONNECT",
    ),
    "diameter": S(
        "tcp {} diameter {}",
        f"{PY} diameter-cer {VIP} {VPORT}",
        pool="p_dia",
        note="one Capabilities-Exchange-Request, answered",
    ),
    "dns": S(
        f"udp {{}} /Common/{P}dns {{}}",
        f"dig +time=2 +tries=1 @{VIP} -p {VPORT} bnc4.example A +short",
        pool="p_dns",
        proto="udp",
        note="one A query over UDP to a stub responder",
    ),
    "botdefense": S(
        f"tcp {{}} http {{}} /Common/{P}bd {{}}",
        f"{CURL} -A 'Mozilla/5.0 (X11; Linux x86_64)' http://{V}/one --next -m8 -o /dev/null -w '%{{http_code}}\\n' "
        f"-A 'Mozilla/5.0 (X11; Linux x86_64)' http://{V}/two",
        note="bot-defense profile, browser user agent",
    ),
    "apm-http": S(
        f"tcp {{}} http {{}} /Common/{P}ap {{}}",
        [
            (
                f"curl -sS -m10 -L -c /var/tmp/{P}jar -b /var/tmp/{P}jar -o /dev/null -w '%{{http_code}} %{{num_redirects}}\\n' http://{V}/one"
                f" --next -m8 -L -c /var/tmp/{P}jar -b /var/tmp/{P}jar -o /dev/null -w '%{{http_code}} %{{num_redirects}}\\n' http://{V}/two"
            ),
            (
                f"curl -sS -m10 -c /var/tmp/{P}jar -b /var/tmp/{P}jar -o /dev/null -w '%{{http_code}}\\n' http://{V}/vdesk/hangup.php3;"
                f" rm -f /var/tmp/{P}jar"
            ),
        ],
        wait=5,
        note="APM over plain HTTP (APM's secure session cookie is not returned by the client, so every request "
        "restarts the policy); APM access profile (Start -> iRule Event agent -> Allow), no authentication; "
        "first request redirected through /my.policy, then a second request, then logout",
    ),
    "asm": S(
        "tcp {} http {} websecurity {}",
        [
            TWO,
            f"{CURL} 'http://{V}/a.php?x=%3Cscript%3Ealert(1)%3C/script%3E&y=1%27%20or%20%271%27=%271'",
        ],
        vs_extra=f" policies {{ /Common/{P}ltmpol_asm {{ }} }}\n",
        wait=5,
        note="ASM (Rapid Deployment template, transparent) via an LTM policy; two clean GETs, then a request "
        "with XSS/SQLi signatures",
    ),
}

# ---- realistic composites (coordinator addendum, 2026-12-02) ----
HTTPS2 = (
    f"curl -ksS -m10 --compressed -o /dev/null -w '%{{http_code}}\\n' https://{V}/one --next -m8 --compressed -o /dev/null "
    f"-w '%{{http_code}}\\n' https://{V}/two"
)
HTTPS2_POST = (
    f"curl -ksS -m10 -o /dev/null -w '%{{http_code}}\\n' -d bodyone https://{V}/one --next -m8 -o /dev/null "
    f"-w '%{{http_code}}\\n' -d bodytwo https://{V}/two"
)
COMP = "tcp {} clientssl { context clientside } serverssl { context serverside } http {} oneconnect {} httpcompression {}"
JAR = f"/var/tmp/{P}jar"
APM_TRAFFIC = [
    (
        f"curl -ksS -m10 -L -c {JAR} -b {JAR} -o /dev/null -w '%{{http_code}} %{{num_redirects}}\\n' https://{V}/one"
        f" --next -m8 -L -c {JAR} -b {JAR} -o /dev/null -w '%{{http_code}} %{{num_redirects}}\\n' https://{V}/two"
    ),
    f"curl -ksS -m10 -c {JAR} -b {JAR} -o /dev/null -w '%{{http_code}}\\n' https://{V}/vdesk/hangup.php3; rm -f {JAR}",
]
ASM_ENABLE = {"HTTP_REQUEST": "ASM::enable /Common/__tcl_lsp_evtflow_egh_asm_blocking"}
BAD = f"curl -ksS -m10 -o /dev/null -w '%{{http_code}}\\n' 'https://{V}/a.php?x=%3Cscript%3Ealert(1)%3C/script%3E&y=1%27%20or%20%271%27=%271'"
MULTI_EVS = [
    "CLIENT_ACCEPTED",
    "HTTP_REQUEST",
    "LB_SELECTED",
    "HTTP_RESPONSE",
    "CLIENT_CLOSED",
]
STACKS.update(
    {
        "comp-a": S(
            COMP,
            HTTPS2,
            pool="p_https",
            note="HTTPS reverse proxy: clientssl + http + serverssl + oneconnect + httpcompression, two keep-alive GETs",
        ),
        "comp-a-post-collect": S(
            COMP,
            HTTPS2_POST,
            pool="p_https",
            extra={**HTTP_COLLECT},
            note="(a) with two keep-alive POSTs and HTTP::collect on both sides",
        ),
        "comp-b-apm": S(
            COMP + f" /Common/{P}ap {{}}",
            APM_TRAFFIC,
            pool="p_https",
            wait=5,
            note="(a) + APM access profile (Start -> iRule Event agent -> Allow, no auth); "
            "GET through /my.policy, second GET, then /vdesk/hangup.php3",
        ),
        "comp-c-asm": S(
            COMP + " websecurity {}",
            [HTTPS2, BAD],
            pool="p_https",
            extra=ASM_ENABLE,
            wait=5,
            note="(a) + websecurity; HTTP_REQUEST enables the owner's compiled blocking ASM policy "
            "/Common/__tcl_lsp_evtflow_egh_asm_blocking (referenced read-only); two clean GETs, then a "
            "request carrying XSS/SQLi signatures",
        ),
        "comp-d-bot": S(
            COMP + f" /Common/{P}bd {{}}",
            HTTPS2.replace(
                "curl -ksS", "curl -ksS -A 'Mozilla/5.0 (X11; Linux x86_64)'"
            ),
            pool="p_https",
            note="(a) + bot-defense profile, browser user agent",
        ),
        "comp-cd-asm-bot": S(
            COMP + f" websecurity {{}} /Common/{P}bd {{}}",
            [HTTPS2, BAD],
            pool="p_https",
            extra=ASM_ENABLE,
            wait=5,
            note="(a) + ASM (as c) + bot-defense",
        ),
        "comp-bcd-apm-asm-bot": S(
            COMP + f" websecurity {{}} /Common/{P}bd {{}} /Common/{P}ap {{}}",
            APM_TRAFFIC,
            pool="p_https",
            extra=ASM_ENABLE,
            wait=5,
            note="(a) + APM + ASM + bot-defense",
        ),
        "comp-h-respond": S(
            COMP,
            HTTPS2,
            pool="p_https",
            extra={"HTTP_REQUEST": 'HTTP::respond 200 content "bnc4 respond"'},
            note="(a), HTTP::respond in HTTP_REQUEST",
        ),
        "comp-h-reject": S(
            COMP,
            HTTPS2,
            pool="p_https",
            extra={"HTTP_REQUEST": "reject"},
            note="(a), reject in HTTP_REQUEST",
        ),
        "comp-h-lbfail": S(
            COMP, HTTPS2, pool="p_dead", note="(a), pool member with no listener"
        ),
        "comp-h-lbfail-empty": S(
            COMP, HTTPS2, pool="p_empty", note="(a), pool with no members"
        ),
        "comp-h-client-rst": S(
            COMP,
            f"{PY} rst-mid-tls {VIP} {VPORT}",
            pool="p_https",
            note="(a), client completes TLS, sends half a request header, then RST",
        ),
        "comp-h-server-close": S(
            COMP,
            HTTPS2.replace("/one", "/close"),
            pool="p_https",
            note="(a), server answers /close with Connection: close, then a second GET",
        ),
        "comp-h-server-abort": S(
            COMP,
            f"curl -ksS -m10 -o /dev/null -w '%{{http_code}}\\n' https://{V}/abort",
            pool="p_https",
            note="(a), server closes without answering",
        ),
        "control-oneconnect-post-collect": S(
            "tcp {} http {} oneconnect {}",
            f"{CURL} -d bodyone http://{V}/one --next -m8 -o /dev/null -w '%{{http_code}}\\n' -d bodytwo http://{V}/two",
            extra=HTTP_COLLECT,
            note="control: Q13 OneConnect case, two keep-alive POSTs with HTTP::collect",
        ),
        "control-oneconnect-idle5": S(
            f"/Common/{P}tcp_idle5 {{ context serverside }} tcp {{ context clientside }} http {{}} oneconnect {{}}",
            f"{CURL} -d bodyone http://{V}/one --next -m8 -o /dev/null -w '%{{http_code}}\\n' -d bodytwo http://{V}/two",
            extra=HTTP_COLLECT,
            wait=15,
            setup=[
                f"ltm profile tcp /Common/{P}tcp_idle5 {{\n defaults-from /Common/tcp\n idle-timeout 5\n}}\n"
            ],
            objects=[("ltm profile tcp", f"/Common/{P}tcp_idle5")],
            note="control: Q13 server-closed case, server-side idle timeout 5 s, 15 s wait",
        ),
        "multi-rules": S(
            "tcp {} http {}",
            TWO,
            rules=[
                {"label": "r1", "events": MULTI_EVS},
                {"label": "r2", "events": MULTI_EVS},
                {"label": "r3", "events": MULTI_EVS, "priority": 100},
                {
                    "label": "r4",
                    "events": MULTI_EVS,
                    "handler_priority": {"HTTP_REQUEST": 900, "CLIENT_ACCEPTED": 1},
                },
            ],
            note="four rules attached r1 r2 r3 r4 with the same handlers; r3 has rule-level `priority 100`; "
            "r4 has `when HTTP_REQUEST priority 900` and `when CLIENT_ACCEPTED priority 1`",
        ),
        "multi-rules-policy": S(
            "tcp {} http {}",
            TWO,
            vs_extra=f" policies {{ /Common/{P}ltmpol_log {{ }} }}\n",
            setup=[
                (
                    f"ltm policy /Common/{P}ltmpol_log {{\n requires {{ http }}\n controls {{ forwarding }}\n"
                    f' rules {{ {P}lr {{ actions {{ 0 {{ log write message "tcl:{TAG}|multi-rules-policy|POLICY_REQUEST@pol|[clock clicks]|-|0|-|-|0" }}'
                    f" 1 {{ forward select pool /Common/{P}p_http }}"
                    f' 2 {{ log write response message "tcl:{TAG}|multi-rules-policy|POLICY_RESPONSE@pol|[clock clicks]|-|0|-|-|0" }} }} }} }}\n'
                    f" strategy /Common/first-match\n}}\n"
                )
            ],
            objects=[("ltm policy", f"/Common/{P}ltmpol_log")],
            rules=[
                {
                    "label": "r1",
                    "events": MULTI_EVS
                    + ["HTTP_REQUEST_SEND", "HTTP_RESPONSE_RELEASE"],
                }
            ],
            note="one rule plus an LTM policy with a request log action, a forward action and a response log action",
        ),
    }
)

# APM and ASM objects: created by `setup` (APM items, policy and profile in one merge, since mcpd refuses an
# irule-event agent in a policy no profile references), removed by `teardown`.
APM_AGENTS = [
    f"apm policy agent irule-event /Common/{P}apm_ag {{ id BNC4_agent }}\n",
    f"apm policy agent ending-allow /Common/{P}apm_allow_ag {{ }}\n",
    f"apm policy agent ending-deny /Common/{P}apm_deny_ag {{ }}\n",
]
APM_CONF = (
    f"apm policy policy-item /Common/{P}apm_allow {{ agents {{ /Common/{P}apm_allow_ag {{ type ending-allow }} }} caption Allow color 1 item-type ending }}\n"
    f"apm policy policy-item /Common/{P}apm_deny {{ agents {{ /Common/{P}apm_deny_ag {{ type ending-deny }} }} caption Deny color 2 item-type ending }}\n"
    f"apm policy policy-item /Common/{P}apm_agent {{ agents {{ /Common/{P}apm_ag {{ type irule-event }} }} caption iRule color 1 item-type action rules {{ {{ caption fallback next-item /Common/{P}apm_allow }} }} }}\n"
    f"apm policy policy-item /Common/{P}apm_start {{ caption Start rules {{ {{ caption fallback next-item /Common/{P}apm_agent }} }} }}\n"
    f"apm policy access-policy /Common/{P}apm_pol {{ default-ending /Common/{P}apm_deny start-item /Common/{P}apm_start items {{ /Common/{P}apm_start {{ priority 1 }} /Common/{P}apm_agent {{ priority 2 }} /Common/{P}apm_allow {{ priority 3 }} /Common/{P}apm_deny {{ priority 4 }} }} }}\n"
    f"apm profile access /Common/{P}ap {{ access-policy /Common/{P}apm_pol defaults-from /Common/access accept-languages {{ en }} }}\n"
)
ASM_CMD = f"create asm policy /Common/{P}asm policy-template POLICY_TEMPLATE_RAPID_DEPLOYMENT active encoding utf-8"
ASM_LTMPOL = (
    f"ltm policy /Common/{P}ltmpol_asm {{\n controls {{ asm }}\n requires {{ http }}\n"
    f" rules {{ {P}r1 {{ actions {{ 0 {{ asm enable policy /Common/{P}asm }} }} }} }}\n strategy /Common/first-match\n}}\n"
)
MODULE_OBJECTS = [
    ("ltm policy", f"/Common/{P}ltmpol_asm"),
    ("asm policy", f"/Common/{P}asm"),
    ("apm profile access", f"/Common/{P}ap"),
    ("apm policy access-policy", f"/Common/{P}apm_pol"),
    *[
        ("apm policy policy-item", f"/Common/{P}apm_{n}")
        for n in ("start", "agent", "allow", "deny")
    ],
    *[
        ("apm policy agent " + k, f"/Common/{P}{n}")
        for k, n in (
            ("irule-event", "apm_ag"),
            ("ending-allow", "apm_allow_ag"),
            ("ending-deny", "apm_deny_ag"),
        )
    ],
    *[
        ("apm policy customization-group", f"/Common/{P}{n}")
        for n in (
            "ap_logout",
            "ap_eps",
            "ap_errormap",
            "ap_framework_installation",
            "ap_general_ui",
            "apm_deny_ag_logout",
        )
    ],
]


def apply_stack_defs(extra_module: str | None) -> None:
    if extra_module:
        import importlib

        STACKS.update(importlib.import_module(extra_module).STACKS)


# ---- rule text ---------------------------------------------------------------------------------------------------


def handler(
    stack: str, ev: str, extra: str = "", label: str = "", prio: int | None = None
) -> str:
    probe = (
        f"if {{![info exists {P}c]}} {{ set {P}c [clock clicks]; set {P}n 0 }}; incr {P}n; "
        f"set {P}lp -; foreach {P}k {{TCP::local_port UDP::local_port}} {{ if {{![catch {{${P}k}} {P}v]}} {{ set {P}lp ${P}v; break }} }}; "
        f"set {P}cp -; foreach {P}k {{TCP::client_port UDP::client_port}} {{ if {{![catch {{${P}k}} {P}v]}} {{ set {P}cp ${P}v; break }} }}; "
        f'log local0. "{TAG}|{stack}|{ev}{"@" + label if label else ""}|[clock clicks]|${P}c|${P}n|${P}lp|${P}cp|[TMM::cmp_unit]"'
    )
    return f"when {ev}{f' priority {prio}' if prio else ''} {{ {probe}\n{extra}\n}}"


def vs_conf(stack: dict, rules: list[str], name: str | None = None) -> str:
    return (
        f"ltm virtual /Common/{name or P + 'vs'} {{\n destination {V}\n mask 255.255.255.255\n"
        f" ip-protocol {stack['proto']}\n profiles {{ {stack['profiles']} }}\n"
        + (f" pool /Common/{P}{stack['pool']}\n" if stack.get("pool") else "")
        + " source-address-translation { type automap }\n"
        + (f" rules {{ {' '.join(rules)} }}\n" if rules else "")
        + stack.get("vs_extra", "")
        + "}\n"
    )


def verify_batch(confs: list[str]) -> list[tuple[int, str]]:
    """`load sys config merge … verify` for each fragment through one tmsh process; returns (ok, message)."""
    d = f"/var/tmp/{P}eo_att"
    files, lines = {}, []
    for n, conf in enumerate(confs):
        files[f"j{n}.conf"] = conf
        lines.append(
            f'run util bash -c "echo ===J {n}"\nload sys config merge file {d}/j{n}.conf verify'
        )
    lines.append('run util bash -c "echo ===J end"')
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as t:
        for name, txt in list(files.items()) + [
            ("batch.tmsh", "\n".join(lines) + "\n")
        ]:
            data = txt.encode()
            ti = tarfile.TarInfo(name)
            ti.size = len(data)
            ti.mtime = int(time.time())
            t.addfile(ti, io.BytesIO(data))
    import subprocess

    subprocess.run(
        [*lab.SSH, lab.BIGIP, f"rm -rf {d} && mkdir -p {d} && tar -m -C {d} -xf -"],
        input=buf.getvalue(),
        check=True,
    )
    out = lab.bigip(
        f"cd {d} && tmsh -q < batch.tmsh 2>&1; rm -rf {d}", timeout=1800
    ).stdout
    parts = re.split(r"^===J (\S+)$", out, flags=re.MULTILINE)
    msgs = {parts[i]: parts[i + 1] for i in range(1, len(parts) - 1, 2)}
    res = []
    for n in range(len(confs)):
        m = msgs.get(str(n), "")
        bad = [
            l.strip()
            for l in m.splitlines()
            if re.match(r"\s*0[0-9a-f]{7}:\d+:", l) or "rror" in l
        ]
        res.append(
            (
                0 if bad else 1,
                " ".join(
                    l for l in bad if "Validating configuration process failed" not in l
                ),
            )
        )
    return res


def attach_check(stack_name: str, stack: dict) -> dict:
    evs = accepted_events()
    confs = [
        f"ltm rule /Common/{P}ra {{\n{handler(stack_name, e)}\n}}\n"
        + vs_conf(stack, [f"/Common/{P}ra"])
        for e in evs
    ]
    # Control: the virtual alone, no rule.
    confs.append(vs_conf(stack, []))
    res = verify_batch(confs)
    ctrl = res[-1]
    out = {
        "control": {"ok": bool(ctrl[0]), "msg": ctrl[1]},
        "accepted": [],
        "refused": {},
    }
    for e, (ok, msg) in zip(evs, res[:-1]):
        if ok:
            out["accepted"].append(e)
        else:
            out["refused"][e] = re.sub(r"\(/Common/[^)]*\)", "(…)", msg)
    return out


# ---- run ---------------------------------------------------------------------------------------------------------

LINE = re.compile(
    re.escape(TAG)
    + r"\|([^|]*)\|([A-Z0-9_]+(?:@[a-z0-9_]+)?)\|(-?\d+)\|(-?\d+|-)\|(\d+)\|([^|]*)\|([^|]*)\|(\d+)"
)


def parse(lines: list[str], stack: str) -> list[dict]:
    rows = []
    for l in lines:
        m = LINE.search(l)
        if m and m.group(1) == stack:
            rows.append(
                {
                    "event": m.group(2),
                    "t": int(m.group(3)),
                    "cid": m.group(4),
                    "seq": int(m.group(5)),
                    "lport": m.group(6),
                    "cport": m.group(7),
                    "tmm": int(m.group(8)),
                }
            )
    rows.sort(key=lambda r: (r["t"], r["seq"]))
    return rows


def side(row: dict, vport: int = VPORT) -> str:
    if row["lport"] == str(vport):
        return "client"
    if row["lport"] in ("-", ""):
        return "?"
    return "server"


def run_stack(name: str, stack: dict, repeats: int, attach_first: bool = True) -> dict:
    rule, vs = f"/Common/{P}r_eo", f"/Common/{P}vs"
    objs = [("ltm virtual", vs), ("ltm rule", rule), *stack["objects"]]
    lab.require_absent(*objs)
    rec: dict = {
        "stack": name,
        "profiles": stack["profiles"],
        "pool": stack.get("pool"),
        "proto": stack["proto"],
        "note": stack["note"],
        "extra": stack["extra"],
        "traffic": stack["traffic"],
        "measured": time.strftime("%Y-%m-%d %H:%M:%SZ", time.gmtime()),
    }
    try:
        for conf in stack["setup"]:
            rc, out = lab.load(conf)
            if rc != 0:
                rec["setup_error"] = out
                return rec
        if stack.get("rules"):
            evs = []
        elif attach_first:
            rec["attach"] = attach_check(name, stack)
            evs = rec["attach"]["accepted"]
        else:
            evs = [e for e in accepted_events()]
        if stack.get("rules"):
            # several rules on the virtual, attached in list order; each may carry a rule-level `priority`
            # statement and per-handler priorities
            names, text = [], ""
            for spec in stack["rules"]:
                rn = f"/Common/{P}r_eo_{spec['label']}"
                names.append(rn)
                objs.append(("ltm rule", rn))
                hp = spec.get("handler_priority", {})
                body = "\n".join(
                    handler(
                        name, e, stack["extra"].get(e, ""), spec["label"], hp.get(e)
                    )
                    for e in spec["events"]
                )
                pr = f"priority {spec['priority']}\n" if spec.get("priority") else ""
                text += f"ltm rule {rn} {{\n{pr}{body}\n}}\n"
            rec["rule"] = text
            attached = names
        else:
            body = "\n".join(handler(name, e, stack["extra"].get(e, "")) for e in evs)
            rec["rule"] = f"ltm rule {rule} {{\n{body}\n}}\n"
            attached = [rule]
        rc, out = lab.load(rec["rule"])
        rec["rule_load"] = {"rc": rc, "out": out}
        if rc != 0:
            return rec
        rc, out = lab.load(vs_conf(stack, attached))
        rec["vs_load"] = {"rc": rc, "out": out}
        if rc != 0:
            return rec
        time.sleep(1)
        rec["runs"] = []
        for i in range(repeats):
            mark = lab.log_mark()
            tr = []
            for cmd in stack["traffic"]:
                try:
                    r = lab.client(cmd, timeout=60)
                    tr.append(
                        {
                            "cmd": cmd,
                            "rc": r.returncode,
                            "out": r.stdout[-600:],
                            "err": r.stderr[-600:],
                        }
                    )
                except Exception as ex:  # noqa: BLE001 - a hung client is a result, not a harness failure
                    tr.append(
                        {
                            "cmd": cmd,
                            "rc": None,
                            "out": "",
                            "err": f"harness: {type(ex).__name__}",
                        }
                    )
                    lab.client(
                        f"pkill -f '[c]url .*{VIP}:{VPORT}' ; pkill -f '[p]ython3 {PEERS} [a-z-]*client' ; true"
                    )
            time.sleep(stack["wait"])
            lines = lab.log_since(mark, f"{TAG}|{name}|")
            errs = [
                l[l.find("TCL error") :][:300]
                for l in lab.log_since(mark, "TCL error")
                if f"{P}r_eo" in l
            ][:20]
            rst = [
                l[l.find("RST sent") :][:300]
                for l in lab.log_since(mark, "RST sent")
                if f":{VPORT}" in l or ":1998" in l
            ]
            rows = parse(lines, name)
            rec["runs"].append(
                {"traffic": tr, "rows": rows, "tcl_errors": errs, "rst": rst}
            )
            time.sleep(1)
    finally:
        rec["cleanup"] = lab.delete(
            ("ltm virtual", vs),
            *[o for o in objs if o[0] == "ltm rule"],
            *stack["objects"],
        )
    return rec


def summarize(rec: dict) -> str:
    out = [f"== {rec['stack']}: {rec['profiles']}"]
    if "attach" in rec:
        out.append(
            f"   attach accepted {len(rec['attach']['accepted'])}, refused {len(rec['attach']['refused'])};"
            f" control ok={rec['attach']['control']['ok']} {rec['attach']['control']['msg'][:200]}"
        )
    for k in ("setup_error", "rule_load", "vs_load"):
        if k in rec and (k == "setup_error" or rec[k]["rc"] != 0):
            out.append(f"   {k}: {rec[k]}")
    for i, run in enumerate(rec.get("runs", [])):
        cids = {}
        for r in run["rows"]:
            cids.setdefault(r["cid"], []).append(r)
        out.append(
            f"   run {i}: traffic "
            + " / ".join(
                f"rc={t['rc']} {t['out'].strip()[:80]!r} {t['err'].strip()[:80]!r}"
                for t in run["traffic"]
            )
        )
        for cid, rows in cids.items():
            out.append(
                f"     cid {cid}: "
                + " ".join(f"{r['event']}[{side(r)[0]}]" for r in rows)
            )
        if run["tcl_errors"]:
            out.append("     TCL errors: " + " | ".join(run["tcl_errors"][:3]))
        if run["rst"]:
            out.append("     RST: " + " | ".join(run["rst"][:3]))
    return "\n".join(out)


# ---- setup / teardown ----------------------------------------------------------------------------------------------


def setup() -> None:
    lab.require_absent(*SETUP_OBJECTS)
    import subprocess

    with open(os.path.join(HERE, "event_order_peers.py")) as source:
        peer_source = source.read()
    subprocess.run(
        [*lab.SSH, lab.CLIENT, f"cat > {PEERS}"],
        input=peer_source,
        text=True,
        check=True,
    )
    lab.client(
        f"test -f /var/tmp/{P}eo.crt || openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=bnc4-eo "
        f"-keyout /var/tmp/{P}eo.key -out /var/tmp/{P}eo.crt >/dev/null 2>&1"
    )
    lab.client(f"pkill -f 'python3 [/]{PEERS[1:]}' ; true")
    for c in PEER_CMDS:
        lab.client(f"setsid nohup python3 {PEERS} {c} </dev/null >/dev/null 2>&1 &")
    time.sleep(1)
    print(lab.client("ss -ltnup | grep -E ':199(8[0-9])'").stdout)
    for conf in SETUP:
        rc, out = lab.load(conf)
        print("setup rc", rc, out.strip().splitlines()[-1:] if rc else "")
    setup_modules()


def setup_modules() -> None:
    for conf in APM_AGENTS + [APM_CONF]:
        rc, out = lab.load(conf)
        print("apm rc", rc, out.strip().splitlines()[-1:] if rc else "")
    print(
        lab.tmsh(
            f"modify apm profile access /Common/{P}ap generation-action increment",
            ASM_CMD,
        )
    )
    rc, out = lab.load(ASM_LTMPOL)
    print("asm ltm policy rc", rc, out.strip().splitlines()[-1:] if rc else "")


def teardown() -> None:
    left = lab.delete(
        ("ltm virtual", f"/Common/{P}vs"),
        ("ltm rule", f"/Common/{P}r_eo"),
        *MODULE_OBJECTS,
        *reversed(SETUP_OBJECTS),
    )
    # the pattern must not match this shell's own command line, so the files are removed in a second call
    lab.client(f"pkill -f 'python3 [/]{PEERS[1:]}'; true")
    lab.client(f"rm -f {PEERS} /var/tmp/{P}eo.crt /var/tmp/{P}eo.key")
    print("cleanup problems:", left)


def main() -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("cmd", choices=["setup", "run", "teardown", "list", "merge"])
    ap.add_argument("args", nargs="*")
    ap.add_argument("--repeats", type=int, default=3)
    ap.add_argument("--no-attach-check", action="store_true")
    ap.add_argument(
        "--stacks", default=None, help="module in this directory exporting more STACKS"
    )
    a = ap.parse_args()
    apply_stack_defs(a.stacks)
    os.makedirs(RUNS, exist_ok=True)
    if a.cmd == "setup":
        setup()
    elif a.cmd == "teardown":
        teardown()
    elif a.cmd == "list":
        print(
            "\n".join(f"{k}: {v['profiles']} — {v['note']}" for k, v in STACKS.items())
        )
    elif a.cmd == "merge":
        out = {}
        for f in sorted(os.listdir(RUNS)):
            if f.endswith(".json"):
                with open(os.path.join(RUNS, f)) as _json_stream:
                    out[f[:-5]] = json.load(_json_stream)
        with open(a.args[0], "w") as _json_stream:
            json.dump(out, _json_stream, indent=1)
    else:
        for name in a.args:
            rec = run_stack(name, STACKS[name], a.repeats, not a.no_attach_check)
            with open(f"{RUNS}/{name}.json", "w") as _json_stream:
                json.dump(rec, _json_stream, indent=1)
            print(summarize(rec), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
