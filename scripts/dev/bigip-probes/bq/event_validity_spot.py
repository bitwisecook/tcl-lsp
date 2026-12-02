#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Spot-check cells where the checker tables, the measured loader matrix and the LSP registry disagree.

For each cell (event, call) two things are measured:

1. Loader: `when EVENT { if {0} { CALL } }` alone in a rule, checked with `load sys config merge … verify`
   (nothing is created). Recorded as `valid`, `invalid` (an error naming the event context), `invalid-warn` (loads,
   with the "not caught before" warning) or the other error text.
2. Run time: the call is executed in that event on a virtual server built from one of the `event_order.py` stacks
   (`event_order.py setup` must have run). A call the loader refuses literally is executed through `eval` of a list
   built at run time, which the loader does not see. Every call runs under `catch`; the handler logs
   `BNCv4|EVENT|label|rc|result`.

Usage: event_validity_spot.py OUT.json
"""

import json
import re
import sys
import time

import lab
import event_order as eo

P, TAG = eo.P, "BNCv4"

# (label, event, call, stack, why)
CELLS = [
    # registry legal, measured loader invalid
    (
        "http-host-resp",
        "HTTP_RESPONSE",
        "HTTP::host",
        "tcp-http",
        "registry legal / loader invalid",
    ),
    (
        "http-method-resp",
        "HTTP_RESPONSE",
        "HTTP::method",
        "tcp-http",
        "registry legal / loader invalid",
    ),
    (
        "http-path-resp",
        "HTTP_RESPONSE",
        "HTTP::path",
        "tcp-http",
        "registry legal / loader invalid",
    ),
    (
        "http-query-resp",
        "HTTP_RESPONSE",
        "HTTP::query",
        "tcp-http",
        "registry legal / loader invalid",
    ),
    (
        "http-path-srvconn",
        "SERVER_CONNECTED",
        "HTTP::path",
        "tcp-http",
        "registry legal / loader invalid",
    ),
    (
        "http-status-reqsend",
        "HTTP_REQUEST_SEND",
        "HTTP::status",
        "tcp-http",
        "registry legal / loader invalid",
    ),
    (
        "http-retry-req",
        "HTTP_REQUEST",
        "HTTP::retry {GET / HTTP/1.1\r\nHost: x\r\n\r\n}",
        "tcp-http",
        "registry legal / loader invalid",
    ),
    (
        "lb-reselect-req",
        "HTTP_REQUEST",
        "LB::reselect",
        "tcp-http",
        "registry legal / loader invalid",
    ),
    (
        "ssl-cert-count-ca",
        "CLIENT_ACCEPTED",
        "SSL::cert count",
        "tcp-clientssl-http",
        "registry legal / loader invalid",
    ),
    (
        "ssl-handshake-ca",
        "CLIENT_ACCEPTED",
        "SSL::is_renegotiation_secure",
        "tcp-clientssl-http",
        "registry legal / loader invalid",
    ),
    (
        "json-root-req",
        "HTTP_REQUEST",
        "JSON::root",
        "tcp-http",
        "registry legal / loader invalid",
    ),
    (
        "dns-tsig-lbsel",
        "LB_SELECTED",
        "DNS::tsig exists",
        "tcp-http",
        "registry legal / loader invalid",
    ),
    # registry illegal, measured loader loads, no checker profile dependency
    (
        "uri-query-ca",
        "CLIENT_ACCEPTED",
        'URI::query "/a?b=1&c=2" c',
        "tcp-http",
        "registry illegal / loader valid",
    ),
    (
        "uri-query-lbsel",
        "LB_SELECTED",
        'URI::query "/a?b=1&c=2" b',
        "tcp-http",
        "registry illegal / loader valid",
    ),
    (
        "flow-priority-req",
        "HTTP_REQUEST",
        "FLOW::priority",
        "tcp-http",
        "registry illegal / loader valid",
    ),
    (
        "sse-field-req",
        "HTTP_REQUEST",
        "SSE::field get data",
        "tcp-http",
        "registry illegal / loader valid",
    ),
    (
        "lb-decisionlog-srvconn",
        "SERVER_CONNECTED",
        "LB::enable_decisionlog",
        "tcp-http",
        "registry illegal / loader valid",
    ),
    (
        "rewrite-disable-ca",
        "CLIENT_ACCEPTED",
        "REWRITE::disable",
        "tcp-http",
        "registry illegal / loader valid",
    ),
    (
        "imid-lbsel",
        "LB_SELECTED",
        "imid",
        "tcp-http",
        "registry illegal / loader valid",
    ),
    (
        "flow-this-lbsel",
        "LB_SELECTED",
        "FLOW::this",
        "tcp-http",
        "registry illegal / loader valid",
    ),
    (
        "datagram-ip-lbsel",
        "LB_SELECTED",
        "DATAGRAM::ip tos",
        "tcp-http",
        "registry illegal / loader valid",
    ),
    # registry illegal, loader loads, the checker records an attach-time profile dependency
    # attaching HTTP::method in SERVER_CONNECTED to a tcp+http virtual is refused ("requires an associated FASTHTTP
    # profile"), so it gets no run-time row here
    (
        "http-method-srvconn",
        "SERVER_CONNECTED",
        "HTTP::method",
        None,
        "registry illegal / loader valid / dep {FASTHTTP}",
    ),
    (
        "http-payload-ca",
        "CLIENT_ACCEPTED",
        "HTTP::payload length",
        "tcp-http",
        "registry illegal / loader valid / dep {HTTP ICAP}",
    ),
    (
        "ssl-sessionsecret-req",
        "HTTP_REQUEST",
        "SSL::sessionsecret",
        "tcp-clientssl-http",
        "registry illegal / loader valid / dep {CLIENTSSL SERVERSSL PERSIST}",
    ),
    (
        "http2-version-ca",
        "CLIENT_ACCEPTED",
        "HTTP2::version",
        "http2",
        "registry illegal / loader valid / dep HTTP2",
    ),
    (
        "http2-active-req",
        "HTTP_REQUEST",
        "HTTP2::active",
        "http2",
        "control: registry legal / loader valid",
    ),
    # checker tables and loader disagree
    (
        "ssl-alpn-chello",
        "CLIENTSSL_CLIENTHELLO",
        "SSL::alpn",
        "http2",
        "oracle invalid-warn / loader invalid / registry legal",
    ),
    (
        "access-session-classif",
        "CLASSIFICATION_DETECTED",
        "ACCESS::session sid",
        None,
        "oracle invalid / loader valid / registry legal",
    ),
    (
        "diameter-retry-reqdata",
        "HTTP_REQUEST_DATA",
        "DIAMETER::retry 1",
        None,
        "oracle invalid / loader invalid-warn / registry illegal",
    ),
    (
        "compress-method-ri",
        "RULE_INIT",
        "COMPRESS::method prefer gzip",
        None,
        "oracle invalid / loader invalid-warn",
    ),
    ("close-ri", "RULE_INIT", "close $c", None, "oracle invalid / loader valid"),
    ("proc-ri", "RULE_INIT", "proc", None, "oracle invalid / loader valid"),
    ("timing-ri", "RULE_INIT", "timing", None, "oracle invalid / loader valid"),
    ("priority-ri", "RULE_INIT", "priority", None, "oracle invalid / loader valid"),
]


def loader_checks() -> dict:
    confs = [
        f"ltm rule /Common/{P}rv {{\nwhen {ev} {{\n  if {{0}} {{\n    {call}\n  }}\n}}\n}}\n"
        for _, ev, call, _, _ in CELLS
    ]
    out = {}
    for (label, ev, call, _, _), (ok, msg) in zip(CELLS, eo.verify_batch(confs)):
        if ok:
            out[label] = {"verdict": "valid", "msg": ""}
            continue
        if "not valid in current event context" in msg or "not valid in" in msg:
            v = "invalid"
        elif "were not caught before" in msg:
            v = "invalid-warn"
        else:
            v = "error"
        out[label] = {"verdict": v, "msg": msg[:400]}
    # `verify` treats a warning as success, so re-read warnings for the ok ones
    return out


def loader_warns() -> dict:
    """Load each cell for real (one rule, deleted at once) to see warnings `verify` does not report."""
    out = {}
    for label, ev, call, _, _ in CELLS:
        name = f"/Common/{P}rv"
        lab.require_absent(("ltm rule", name))
        rc, msg = lab.load(
            f"ltm rule {name} {{\nwhen {ev} {{\n  if {{0}} {{\n    {call}\n  }}\n}}\n}}\n"
        )
        lab.delete(("ltm rule", name))
        out[label] = {
            "rc": rc,
            "msg": " ".join(l.strip() for l in msg.splitlines()[2:])[:400],
        }
    return out


def verdict(load: dict) -> str:
    m = load["msg"]
    if load["rc"] == 0:
        return (
            "invalid-warn"
            if "not caught before" in m or "not valid in" in m
            else "valid"
        )
    if "not valid in current event context" in m or "not valid in RULE_INIT" in m:
        return "invalid"
    if "not valid in the current scope" in m:
        return "invalid-scope"
    return "error-other"


def runtime(loader: dict) -> dict:
    by_stack: dict[str, dict[str, list]] = {}
    for label, ev, call, stack, _ in CELLS:
        if stack:
            by_stack.setdefault(stack, {}).setdefault(ev, []).append((label, call))
    res = {}
    for stack, evs in by_stack.items():
        st = eo.STACKS[stack]
        handlers = []
        for ev, calls in evs.items():
            body = []
            for label, call in calls:
                if loader[label] in ("valid", "invalid-warn"):
                    expr = f"catch {{ {call} }} {P}r"
                    mode = "literal"
                else:
                    words = " ".join(call.split())
                    expr = f"catch {{ eval [list {words}] }} {P}r"
                    mode = "eval"
                body.append(
                    f"set {P}rc [{expr}]; regsub -all {{[\\r\\n|]+}} ${P}r {{ / }} {P}r; "
                    f'log local0. "{TAG}|{ev}|{label}|{mode}|${P}rc|[string range ${P}r 0 200]|end"'
                )
            handlers.append(f"when {ev} {{\n" + "\n".join(body) + "\n}")
        rule = f"/Common/{P}rv"
        vs = f"/Common/{P}vs"
        lab.require_absent(("ltm rule", rule), ("ltm virtual", vs))
        rec = {"rule": "\n".join(handlers)}
        try:
            rc, out = lab.load(f"ltm rule {rule} {{\n{rec['rule']}\n}}\n")
            rec["rule_load"] = {"rc": rc, "out": out[-600:]}
            if rc == 0:
                rc, out = lab.load(eo.vs_conf(st, [rule]))
                rec["vs_load"] = {"rc": rc, "out": out[-600:]}
                if rc == 0:
                    time.sleep(1)
                    mark = lab.log_mark()
                    rec["traffic"] = [
                        lab.client(c, timeout=60).stdout[-300:] for c in st["traffic"]
                    ]
                    time.sleep(st["wait"])
                    rec["log"] = sorted(
                        {l[l.find(TAG) :] for l in lab.log_since(mark, TAG + "|")}
                    )
                    rec["tcl_errors"] = [
                        l[l.find("TCL error") :][:300]
                        for l in lab.log_since(mark, "TCL error")
                        if f"{P}rv" in l
                    ]
        finally:
            rec["cleanup"] = lab.delete(("ltm virtual", vs), ("ltm rule", rule))
        res[stack] = rec
    return res


def main() -> int:
    out = {
        "cells": [
            dict(zip(("label", "event", "call", "stack", "why"), c)) for c in CELLS
        ]
    }
    out["loader_verify"] = loader_checks()
    out["loader_load"] = loader_warns()
    out["loader"] = {label: verdict(v) for label, v in out["loader_load"].items()}
    out["runtime"] = runtime(out["loader"])
    per = {}
    for stack, rec in out["runtime"].items():
        for l in rec.get("log", []):
            p = l.split("|")
            if len(p) >= 7:
                per.setdefault(p[2], []).append(
                    {"mode": p[3], "rc": int(p[4]), "result": "|".join(p[5:-1])}
                )
    out["runtime_by_label"] = per
    json.dump(out, open(sys.argv[1], "w"), indent=1)
    for label, ev, call, stack, why in CELLS:
        lv = out["loader_verify"][label]
        ll = out["loader_load"][label]
        rt = per.get(label)
        print(
            f"{label:24} {ev:24} {call[:32]:32} loader={out['loader'][label]:13} "
            f"run={rt[0] if rt else '-'}  [{why}]"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
