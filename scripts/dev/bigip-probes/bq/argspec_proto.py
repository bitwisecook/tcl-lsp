#!/usr/bin/env python3
# tcl-lsp — Copyright (C) 2026 James Deucker (bitwisecook) — SPDX: AGPL-3.0-or-later
"""Exercise a protocol/plugin iRule command family at run time in its own event and profile context.

Each case's call is INLINED in the handler (not eval'd — eval triggers a suspend-context error for some commands) and
loaded one rule per case: a load failure records the loader verdict, a load success attaches the rule to a virtual
with the family's profiles, runs the family's traffic and captures the logged result.

Parallel-safe: every object is named with the slot prefix (`bnc<slot>_…`), the virtual listens on port 19920+slot,
and the log tag carries the slot. The shared case file is only READ; results go to RUNS/proto/<FAMILY>.json
({case index: runtime record}) and argspec_proto_merge.py folds them in.

Family definitions live in a module (default: this file's FAMS) passed with --fams; strings may use the tokens
@P@ (object prefix, e.g. `bnc3_`), @PORT@ (virtual port), @VIP@, @CLIENT@ (traffic host address).

Family keys:
  ns            list of command namespaces / names to run (all generated cases of those commands)
  only          optional list of exact command names (restricts ns)
  event         event the call runs in; events={command: event} overrides per command
  profiles      virtual profiles; ip_protocol (default: udp if profiles start with udp, else tcp)
  setup         list of config fragments loaded once before the run; objects = [(kind, name)] deleted after
  pool          optional pool config replacing the default HTTP-backend pool `/Common/@P@pool`
  vs_extra      extra lines inside the virtual
  extra_rule    extra Tcl appended to every rule (other `when` handlers, e.g. a collect in CLIENT_ACCEPTED)
  traffic       shell command run on the traffic host per case; client_setup / client_teardown run once
  NOTE: a client_teardown/client_setup `pkill -f` pattern must not match its own shell's command line (which also
        contains any path it removes or writes): use e.g. `pkill -f 'python[3] /var/tmp/@P@peer'`, not the bare path.
        Start servers with `setsid nohup … &` or they die with the ssh session.
  ship_peers    copy proto_peers.py to /var/tmp/@P@proto_peers.py on the traffic host
  wait          seconds to wait after traffic (default 3)
  dest, mask    virtual destination (default @VIP@:@PORT@) and mask (default host mask), e.g. for an IPv6 virtual
  no_pool       virtual gets no default pool (message-routing virtuals refuse one); no_snat: no SNAT automap
  hex / hexcmds hex-encode the returned value (all commands / listed commands) so binary results survive logging
  post_rule     config fragments loaded after the case rule (token @RP@ = the case rule's name), e.g. an internal
                virtual that carries the rule; post_objects = [(kind, name)] deleted after each case
  main_rules    False: the main virtual does not get the case rule (it runs on a post_rule virtual instead)

Usage: argspec_proto.py FAMILY --slot N [--fams module_name]
"""

import argparse
import importlib
import json
import os
import sys
import time

import lab

RUNS = "/tmp/claude-501/bq/runs"
MERGED = f"{RUNS}/argspec-merged.json"


def http_traffic(path="/a?q=1", extra="", scheme="http"):
    return f"curl -sS{'k' if scheme == 'https' else ''} -m8 -o /dev/null {extra} '{scheme}://@VIP@:@PORT@{path}'"


FAMS = {
    "BOTDEFENSE": {
        "ns": ["BOTDEFENSE"],
        "event": "BOTDEFENSE_REQUEST",
        "profiles": "tcp {} http {} /Common/@P@bd {}",
        "setup": ["security bot-defense profile /Common/@P@bd { }\n"],
        "objects": [("security bot-defense profile", "/Common/@P@bd")],
        "traffic": http_traffic(extra="-A 'Mozilla/5.0'"),
    },
    "HTTP2": {
        "ns": ["HTTP2"],
        "event": "HTTP_REQUEST",
        "profiles": "tcp {} /Common/@P@cssl2 { context clientside } http {} http2 {}",
        "setup": [
            "ltm profile client-ssl /Common/@P@cssl2 { defaults-from /Common/clientssl renegotiation disabled }\n"
        ],
        "objects": [("ltm profile client-ssl", "/Common/@P@cssl2")],
        "traffic": "curl -sk -m8 --http2 -o /dev/null 'https://@VIP@:@PORT@/a?q=1'",
    },
    "SIP": {
        "ns": ["SIP"],
        "event": "SIP_REQUEST",
        "profiles": "tcp {} sip {}",
        "traffic": "printf 'INVITE sip:bq@ex SIP/2.0\\r\\nVia: SIP/2.0/TCP @CLIENT@\\r\\nFrom: <sip:a@x>\\r\\nTo: <sip:bq@ex>\\r\\n"
        "Call-ID: bnc1\\r\\nCSeq: 1 INVITE\\r\\nContent-Length: 0\\r\\n\\r\\n' | nc -w3 @VIP@ @PORT@ >/dev/null 2>&1 || true",
    },
    "MQTT": {
        "ns": ["MQTT"],
        "event": "MQTT_CLIENT_INGRESS",
        "profiles": "tcp {} mqtt {}",
        "ship_peers": True,
        "traffic": "python3 /var/tmp/@P@proto_peers.py mqtt-publish @VIP@ @PORT@ 61fffec3a97a >/dev/null 2>&1 || true",
    },
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("family")
    ap.add_argument("--slot", type=int, required=True)
    ap.add_argument(
        "--fams", default=None, help="module (in this directory) exporting FAMS"
    )
    a = ap.parse_args()
    fams = importlib.import_module(a.fams).FAMS if a.fams else FAMS
    f = fams[a.family]
    P, PORT = f"bnc{a.slot}_", 19920 + a.slot

    def sub(s):
        return (
            s.replace("@P@", P)
            .replace("@PORT@", str(PORT))
            .replace("@VIP@", lab.VIP)
            .replace("@CLIENT@", lab.CLIENT_ADDR)
        )

    with open(MERGED) as _json_stream:
        cases = json.load(_json_stream)["cases"]
    only = set(f.get("only") or ())
    idx = [
        i
        for i, c in enumerate(cases)
        if any(c["command"] == n or c["command"].startswith(n + "::") for n in f["ns"])
        and (not only or c["command"] in only)
    ]
    pool, vs, rp = f"/Common/{P}pool", f"/Common/{P}vs", f"/Common/{P}rp"
    objects = [(k, sub(n)) for k, n in f.get("objects", [])]
    lab.require_absent(
        ("ltm pool", pool), ("ltm virtual", vs), ("ltm rule", rp), *objects
    )
    lab.ensure_backend()
    pool_conf = (
        sub(f["pool"])
        if f.get("pool")
        else (
            f"ltm pool {pool} {{\n members {{ {lab.CLIENT_ADDR}:{lab.BACKEND_PORT} {{ address {lab.CLIENT_ADDR} }} }}\n monitor none\n}}\n"
        )
    )
    out_path = f"{RUNS}/proto/{a.family}.json"
    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    results = {}
    if os.path.exists(out_path):
        with open(out_path) as source:
            results = json.load(source)
    tag = (
        "BNCq" + str(a.slot) + "".join(ch for ch in a.family if ch.isalnum())
    )  # full family name: no cross-family matches
    proto = f.get("ip_protocol") or (
        "udp" if f["profiles"].lstrip().startswith("udp") else "tcp"
    )
    try:
        rc, out = lab.load(pool_conf)
        assert rc == 0, out
        for conf in f.get("setup", []):
            rc, out = lab.load(sub(conf))
            assert rc == 0, out
        if f.get("ship_peers"):
            with open("proto_peers.py") as source:
                peer_source = source.read()
            lab.client(
                f"cat > /var/tmp/{P}proto_peers.py <<'PY'\n" + peer_source + "\nPY"
            )
        if f.get("client_setup"):
            lab.client(sub(f["client_setup"]))
        for n, i in enumerate(idx):
            call, cmd = cases[i]["call"], cases[i]["command"]
            ev = (f.get("events") or {}).get(cmd, f["event"])
            hexit = (
                "if {!$rc} {binary scan $r H* r}; "
                if (f.get("hex") or cmd in f.get("hexcmds", ()))
                else ""
            )
            rule = (
                f"when {ev} {{ set rc [catch {{ {call} }} r]; {hexit}regsub -all {{[\\r\\n|]+}} $r {{ / }} r; "
                f'log local0. "{tag}|{i}|$rc|[string range $r 0 160]|end" }}\n'
                + sub(f.get("extra_rule", ""))
            )
            rec = {"event": ev, "module": "proto-" + a.family}
            rc, out = lab.load(f"ltm rule {rp} {{\n{rule}\n}}\n")
            if rc != 0:
                msg = " ".join(l for l in out.splitlines() if "error" in l.lower())[
                    :160
                ]
                rec.update(
                    rc=1 if ("argument" in msg or "syntax" in msg) else None,
                    result="load: " + msg,
                )
                lab.delete(("ltm rule", rp))
                results[str(i)] = rec
                continue
            post_objs = [
                (k, sub(nm).replace("@RP@", rp)) for k, nm in f.get("post_objects", [])
            ]
            for pc in f.get("post_rule", []):
                prc, pout = lab.load(sub(pc).replace("@RP@", rp))
                assert prc == 0, pout
            rc2, out2 = lab.load(
                f"ltm virtual {vs} {{\n destination {sub(f.get('dest', '@VIP@:@PORT@'))}\n mask {f.get('mask', '255.255.255.255')}\n"
                f" ip-protocol {proto}\n profiles {{ {sub(f['profiles'])} }}\n"
                + ("" if f.get("no_pool") else f" pool {pool}\n")
                + (
                    ""
                    if f.get("no_snat")
                    else " source-address-translation { type automap }\n"
                )
                + (f" rules {{ {rp} }}\n" if f.get("main_rules", True) else "")
                + f"{sub(f.get('vs_extra', ''))}}}\n"
            )
            if rc2 != 0:
                rec.update(
                    rc=None,
                    result="vs-load: "
                    + " ".join(
                        l
                        for l in out2.splitlines()
                        if "error" in l.lower() or l.startswith("0107")
                    )[:300],
                )
                lab.delete(*post_objs, ("ltm rule", rp))
                results[str(i)] = rec
                continue
            time.sleep(1)
            lab.client(sub(f["traffic"]))
            time.sleep(f.get("wait", 3))
            got = None
            for l in lab.bigip(
                f"grep -h '{tag}|{i}|' /var/log/ltm | tail -5"
            ).stdout.splitlines():
                p = l[l.find(tag + "|") :].split("|")
                if len(p) >= 4 and p[-1] == "end" and p[1] == str(i):
                    got = {"rc": int(p[2]), "result": "|".join(p[3:-1])}
            rec.update(got or {"rc": None, "result": f"no result: {ev} did not fire"})
            results[str(i)] = rec
            lab.delete(("ltm virtual", vs), *post_objs, ("ltm rule", rp))
            if (n + 1) % 10 == 0:
                with open(out_path, "w") as _json_stream:
                    json.dump(results, _json_stream)
                print(f"{n + 1}/{len(idx)}", file=sys.stderr, flush=True)
    finally:
        left = lab.delete(
            ("ltm virtual", vs), ("ltm rule", rp), ("ltm pool", pool), *objects
        )
        if f.get("client_teardown"):
            lab.client(sub(f["client_teardown"]))
        if f.get("ship_peers"):
            lab.client(f"rm -f /var/tmp/{P}proto_peers.py")
        with open(out_path, "w") as _json_stream:
            json.dump(results, _json_stream)
        if left:
            print("CLEANUP PROBLEM:", left, file=sys.stderr)
    ok = sum(1 for i in idx if results.get(str(i), {}).get("rc") == 0)
    print(
        f"{a.family}: {len(idx)} cases, {ok} rc=0; results in {out_path}",
        file=sys.stderr,
    )


if __name__ == "__main__":
    main()
