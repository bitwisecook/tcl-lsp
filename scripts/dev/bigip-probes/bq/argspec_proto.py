#!/usr/bin/env python3
# tcl-lsp — Copyright (C) 2026 James Deucker (bitwisecook) — SPDX: AGPL-3.0-or-later
"""Exercise a protocol/plugin iRule command family at run time in its own event and profile context. Each case's call
is INLINED in the handler (not eval'd — eval triggers a suspend-context error for some commands) and loaded one rule
per case: a load failure records the loader verdict, a load success runs the family's traffic and captures the result.
Reads/writes /tmp/claude-501/bq/runs/argspec-merged.json. Usage: argspec_proto.py FAMILY"""

import json, sys, time, re, lab

MERGED = "/tmp/claude-501/bq/runs/argspec-merged.json"


# family -> dict(ns=[namespaces], event, profiles, vs_extra, setup=[conf...], objects=[(type,name)...], traffic, peer=callable|None)
def http_traffic(path="/a?q=1", extra=""):
    return f"curl -sS -m8 -o /dev/null {extra} 'http://192.168.9.24:19912{path}'"


FAMS = {
    "BOTDEFENSE": dict(
        ns=["BOTDEFENSE"],
        event="BOTDEFENSE_REQUEST",
        profiles="tcp {} http {} /Common/bnc_bd {}",
        setup=["security bot-defense profile /Common/bnc_bd { }\n"],
        objects=[("security bot-defense profile", "/Common/bnc_bd")],
        traffic=http_traffic(extra="-A 'Mozilla/5.0'"),
    ),
}

FAMS["HTTP2"] = dict(
    ns=["HTTP2"],
    event="HTTP_REQUEST",
    profiles="tcp {} /Common/bnc_cssl2 { context clientside } http {} http2 {}",
    setup=[
        "ltm profile client-ssl /Common/bnc_cssl2 { defaults-from /Common/clientssl renegotiation disabled }\n"
    ],
    objects=[("ltm profile client-ssl", "/Common/bnc_cssl2")],
    traffic="curl -sk -m8 --http2 -o /dev/null 'https://192.168.9.24:19912/a?q=1'",
)
FAMS["SIP"] = dict(
    ns=["SIP"],
    event="SIP_REQUEST",
    profiles="tcp {} sip {}",
    setup=[],
    objects=[],
    traffic="printf 'INVITE sip:bq@ex SIP/2.0\\r\\nVia: SIP/2.0/TCP 192.168.9.80\\r\\nFrom: <sip:a@x>\\r\\nTo: <sip:bq@ex>\\r\\nCall-ID: bnc1\\r\\nCSeq: 1 INVITE\\r\\nContent-Length: 0\\r\\n\\r\\n' | nc -w3 192.168.9.24 19912 >/dev/null 2>&1 || true",
)
FAMS["MQTT"] = dict(
    ns=["MQTT"],
    event="MQTT_CLIENT_INGRESS",
    profiles="tcp {} mqtt {}",
    setup=[],
    objects=[],
    ship_peers=True,
    traffic="python3 /var/tmp/bnc_proto_peers.py mqtt-publish 192.168.9.24 19912 61fffec3a97a >/dev/null 2>&1 || true",
)


def run(fam):
    f = FAMS[fam]
    b = json.load(open(MERGED))
    cases = b["cases"]
    idx = [
        i
        for i, c in enumerate(cases)
        if any(c["command"] == n or c["command"].startswith(n + "::") for n in f["ns"])
    ]
    lab.require_absent(
        ("ltm pool", "/Common/bnc_pool"),
        ("ltm virtual", "/Common/bnc_vs"),
        ("ltm rule", "/Common/bnc_rp"),
        *f.get("objects", []),
    )
    lab.ensure_backend()
    lab.load(lab.POOL_CONF)
    for conf in f.get("setup", []):
        rc, out = lab.load(conf)
        assert rc == 0, out
    if f.get("ship_peers"):
        lab.client(
            "cat > /var/tmp/bnc_proto_peers.py <<'PY'\n"
            + open("proto_peers.py").read()
            + "\nPY"
        )
    tag = f"BNCp{fam[:3]}"
    done = 0
    try:
        for i in idx:
            call = cases[i]["call"]
            rule = f'when {f["event"]} {{ set rc [catch {{ {call} }} r]; regsub -all {{[\\r\\n|]+}} $r {{ / }} r; log local0. "{tag}|{i}|$rc|[string range $r 0 160]|end" }}'
            rc, out = lab.load(f"ltm rule /Common/bnc_rp {{\n{rule}\n}}\n")
            if rc != 0:
                msg = " ".join(l for l in out.splitlines() if "error" in l.lower())[
                    :120
                ]
                cases[i]["runtime_module"] = {
                    "rc": 1 if "argument" in msg or "syntax" in msg else None,
                    "result": "load: " + msg,
                    "event": f["event"],
                    "module": "proto-" + fam,
                }
                lab.delete(("ltm rule", "/Common/bnc_rp"))
                done += 1
                continue
            vsx = f.get("vs_extra", "")
            rc2, out2 = lab.load(
                f"ltm virtual /Common/bnc_vs {{\n destination 192.168.9.24:19912\n mask 255.255.255.255\n ip-protocol {'udp' if f['profiles'].lstrip().startswith('udp') else 'tcp'}\n profiles {{ {f['profiles']} }}\n pool /Common/bnc_pool\n source-address-translation {{ type automap }}\n rules {{ /Common/bnc_rp }}\n{vsx}}}\n"
            )
            if rc2 != 0:
                cases[i]["runtime_module"] = {
                    "rc": None,
                    "result": "vs-load: "
                    + " ".join(l for l in out2.splitlines() if "error" in l.lower())[
                        :90
                    ],
                    "event": f["event"],
                    "module": "proto-" + fam,
                }
                lab.delete(("ltm rule", "/Common/bnc_rp"))
                done += 1
                continue
            if f.get("peer"):
                f["peer"]()
            time.sleep(1)
            lab.client(f["traffic"])
            time.sleep(3)
            res = None
            for l in lab.bigip(
                f"grep -h '{tag}|' /var/log/ltm | tail -40"
            ).stdout.splitlines():
                l = l[l.find(tag + "|") :]
                p = l.split("|")
                if len(p) >= 4 and p[-1] == "end" and p[1] == str(i):
                    res = {
                        "rc": int(p[2]),
                        "result": "|".join(p[3:-1]),
                        "event": f["event"],
                        "module": "proto-" + fam,
                    }
            cases[i]["runtime_module"] = res or {
                "rc": None,
                "result": f"no result: {f['event']} did not fire (needs deeper protocol state)",
                "event": f["event"],
                "module": "proto-" + fam,
            }
            lab.delete(
                ("ltm virtual", "/Common/bnc_vs"), ("ltm rule", "/Common/bnc_rp")
            )
            done += 1
            if done % 15 == 0:
                json.dump(b, open(MERGED, "w"))
                print(f"{done}/{len(idx)}", file=sys.stderr, flush=True)
    finally:
        lab.delete(
            ("ltm virtual", "/Common/bnc_vs"),
            ("ltm rule", "/Common/bnc_rp"),
            ("ltm pool", "/Common/bnc_pool"),
            *f.get("objects", []),
        )
        json.dump(b, open(MERGED, "w"))
    ok = sum(1 for i in idx if (cases[i].get("runtime_module") or {}).get("rc") == 0)
    print(f"{fam}: {len(idx)} cases, {ok} executed ok", file=sys.stderr)


if __name__ == "__main__":
    run(sys.argv[1])
