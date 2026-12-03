#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Fold `event_order.py` run files into one results file and diff them against the registry's order model.

Usage: event_order_report.py RUNS_DIR REGISTRY_EVENTS_JSONL OUT.json > summary.txt

RUNS_DIR holds one `<stack>.json` per stack (event_order.py's `$BQ_RUNS/event-order`). REGISTRY_EVENTS_JSONL is
`dump_specs meta-events-props`. The registry's master order, once-per-connection and per-request sets and flow
chains are read from `rust/tcl-registry/src/events/event_order.rs` and `rust/tcl-lib-irules/src/flow_chains.rs`.
"""

import collections
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
EV = os.path.join(ROOT, "rust/tcl-registry/src/events")
VPORT = "19970"

CHAIN_FOR = {
    "tcp": "plain_tcp",
    "tcp-collect": "plain_tcp",
    "tcp-http": "tcp_http",
    "tcp-http-post-collect": "tcp_http",
    "tcp-clientssl-http": "tcp_clientssl_http",
    "tcp-clientssl-http-serverssl": "tcp_clientssl_serverssl_http",
    "tcp-clientssl-serverssl-collect": "tcp_clientssl_serverssl_http_collect",
    "dns": "udp_dns",
    "comp-a": "tcp_clientssl_serverssl_http",
    "comp-a-post-collect": "tcp_clientssl_serverssl_http_collect",
}


def registry_model():
    with open(os.path.join(EV, "event_order.rs")) as _file_stream:
        s = _file_stream.read()
    master = [
        e
        for e, _ in re.findall(
            r'event: "([A-Z0-9_]+)",\s*profile_gates: &\[([^\]]*)\]', s
        )
    ]
    gates = {
        e: re.findall(r'"([A-Z0-9_]+)"', g)
        for e, g in re.findall(
            r'event: "([A-Z0-9_]+)",\s*profile_gates: &\[([^\]]*)\]', s
        )
    }

    def fnset(name):
        m = re.search(r"fn " + name + r"\(\).*?\[(.*?)\]\s*\.into_iter", s, re.DOTALL)
        return set(re.findall(r'"([A-Z0-9_]+)"', m.group(1))) if m else set()

    once, per_req = fnset("once_per_connection"), fnset("per_request")
    with open(
        os.path.join(ROOT, "rust/tcl-lib-irules/src/flow_chains.rs")
    ) as _file_stream:
        f = _file_stream.read()
    chains = {}
    for cid, fn in re.findall(
        r'chain_id: "([a-z_0-9]+)".*?steps: ([a-z_0-9]+)\(\)', f, re.DOTALL
    ):
        body = ""
        for m in re.finditer(
            r"fn (" + fn + r"(?:_\d+)?)\(\) -> Vec<FlowStep> \{(.*?)\n\}", f, re.DOTALL
        ):
            body += m.group(2)
        steps = re.findall(
            r'event: "([A-Z0-9_]+)",\s*phase: "([a-z0-9_]+)",\s*conditional: (true|false)',
            body,
        )
        chains[cid] = [(e, c == "true") for e, _, c in steps]
    return master, gates, once, per_req, chains


def side(r):
    if r["lport"] == VPORT:
        return "client"
    if r["lport"] in ("-", ""):
        return "?"
    return "server"


def connections(run):
    cons = collections.OrderedDict()
    for r in sorted(run["rows"], key=lambda r: (r["t"], r["seq"])):
        cons.setdefault(r["cid"], []).append(r)
    out = []
    for cid, rows in cons.items():
        # Rows are ordered by the clock (one TMM per connection here). `seq` is the per-frame counter: a value seen
        # twice means a second variable frame that started as a copy of the first (HTTP/2 streams).
        by_seq = [r["event"] for r in sorted(rows, key=lambda r: r["seq"])]
        by_t = [r["event"] for r in rows]
        frames = max(collections.Counter(r["seq"] for r in rows).values())
        out.append(
            {
                "cid": cid,
                "events": by_t,
                "sides": [side(r) for r in rows],
                "seqs": [r["seq"] for r in rows],
                "tmm": sorted({r["tmm"] for r in rows}),
                "seq_matches_clock": by_seq == by_t,
                "frames": frames,
                "t0": rows[0]["t"],
                "dt_us": [r["t"] - rows[0]["t"] for r in rows],
            }
        )
    return out


def order_violations(seq, master):
    pos = {e: i for i, e in enumerate(master)}
    first = []
    for e in seq:
        b = e.split("@")[0]
        if b not in first:
            first.append(b)
    bad = []
    for i, a in enumerate(first):
        for b in first[i + 1 :]:
            if a in pos and b in pos and pos[a] > pos[b]:
                bad.append((a, b))
    missing = [e for e in first if e not in pos]
    return bad, missing


def main():
    runs_dir, reg_events, out_path = sys.argv[1:4]
    master, _gates, once, per_req, chains = registry_model()
    with open(reg_events) as source:
        props = {
            json.loads(line)["name"]: json.loads(line)
            for line in source
            if line.strip()
        }
    out = {
        "registry": {
            "master_order": master,
            "once_per_connection": sorted(once),
            "per_request": sorted(per_req),
            "flow_chains": {k: [e for e, _ in v] for k, v in chains.items()},
        },
        "stacks": {},
    }
    fired_any = collections.defaultdict(set)
    for f in sorted(os.listdir(runs_dir)):
        if not f.endswith(".json"):
            continue
        with open(os.path.join(runs_dir, f)) as _json_stream:
            rec = json.load(_json_stream)
        name = rec["stack"]
        st = {
            k: rec.get(k)
            for k in (
                "profiles",
                "pool",
                "proto",
                "note",
                "traffic",
                "extra",
                "measured",
            )
        }
        if "attach" in rec:
            st["attach"] = rec["attach"]
        for k in ("setup_error", "rule_load", "vs_load"):
            if k in rec and (k == "setup_error" or rec[k]["rc"] != 0):
                st[k] = rec[k]
        st["runs"] = []
        for run in rec.get("runs", []):
            st["runs"].append(
                {
                    "traffic": [
                        {k: t[k] for k in ("cmd", "rc", "out", "err")}
                        for t in run["traffic"]
                    ],
                    "connections": connections(run),
                    "tcl_errors": run["tcl_errors"],
                    "rst": run["rst"],
                    "timeline": [
                        f"{r['event']}[{side(r)[0]}]"
                        for r in sorted(run["rows"], key=lambda r: r["t"])
                    ],
                }
            )
        seqs = [tuple(tuple(c["events"]) for c in r["connections"]) for r in st["runs"]]
        st["repeats_identical"] = len(set(seqs)) <= 1
        st["distinct_sequences"] = len(set(seqs))
        fired = collections.Counter()
        sides = collections.defaultdict(set)
        per_conn_max = collections.Counter()
        for r in st["runs"]:
            for c in r["connections"]:
                cnt = collections.Counter(c["events"])
                for e, n in cnt.items():
                    per_conn_max[e] = max(per_conn_max[e], n)
                for e, sd in zip(c["events"], c["sides"]):
                    fired[e] += 1
                    sides[e].add(sd)
        st["fired"] = sorted(fired)
        st["max_per_connection"] = dict(per_conn_max)
        st["sides"] = {e: sorted(v) for e, v in sides.items()}
        for e in fired:
            fired_any[e.split("@")[0]].add(name)
        if "attach" in rec:
            st["accepted_not_fired"] = sorted(
                set(rec["attach"]["accepted"]) - {e.split("@")[0] for e in fired}
            )
        # registry diffs
        diffs = []
        first_conn = (
            st["runs"][0]["connections"][0]["events"]
            if st["runs"] and st["runs"][0]["connections"]
            else []
        )
        bad, missing = order_violations(first_conn, master)
        for a, b in bad:
            diffs.append(
                {
                    "kind": "order",
                    "observed": f"{a} before {b}",
                    "registry": f"master order has {b} before {a}",
                }
            )
        for e in missing:
            diffs.append({"kind": "not-in-master-order", "event": e})
        for e, n in per_conn_max.items():
            b = e.split("@")[0]
            if n > 1 and b in once:
                diffs.append(
                    {
                        "kind": "per-connection-but-repeats",
                        "event": b,
                        "max_per_connection": n,
                    }
                )
        for e, sd in sides.items():
            b = e.split("@")[0]
            p = props.get(b)
            if not p or sd == {"?"}:
                continue
            obs = {x for x in sd if x != "?"}
            reg = {
                x
                for x, f in (("client", p["client_side"]), ("server", p["server_side"]))
                if f
            }
            if reg and obs and not obs <= reg:
                diffs.append(
                    {
                        "kind": "side",
                        "event": b,
                        "observed": sorted(obs),
                        "registry": sorted(reg),
                    }
                )
            elif reg and obs and obs != reg:
                diffs.append(
                    {
                        "kind": "side-narrower",
                        "event": b,
                        "observed": sorted(obs),
                        "registry": sorted(reg),
                    }
                )
        ch = CHAIN_FOR.get(name)
        if ch and ch in chains and first_conn:
            obs = [e for e in dict.fromkeys(first_conn)]
            model = [e for e, _ in chains[ch] if e != "RULE_INIT"]
            cond = {e for e, c in chains[ch] if c}
            missing_obs = [e for e in model if e not in obs and e not in cond]
            extra_obs = [e for e in obs if e not in model]
            common = [e for e in obs if e in model]
            mpos = {e: i for i, e in enumerate(model)}
            inv = [
                (a, b)
                for i, a in enumerate(common)
                for b in common[i + 1 :]
                if mpos[a] > mpos[b]
            ]
            diffs.append(
                {
                    "kind": "flow-chain",
                    "chain": ch,
                    "model_not_observed": missing_obs,
                    "observed_not_in_model": extra_obs,
                    "order_inversions": inv,
                }
            )
        st["registry_diffs"] = diffs
        out["stacks"][name] = st
    out["fired_anywhere"] = {e: sorted(v) for e, v in sorted(fired_any.items())}
    with open(out_path, "w") as _json_stream:
        json.dump(out, _json_stream, indent=1)
    for name, st in out["stacks"].items():
        print(
            f"== {name}: {st['profiles']}  identical={st['repeats_identical']} ({st['distinct_sequences']})"
        )
        for i, r in enumerate(st["runs"][:3]):
            for c in r["connections"]:
                frame_count = "" if c["frames"] == 1 else f"(frames={c['frames']:d}) "
                print(
                    f"  run{i} {c['cid'][-6:]} tmm{c['tmm']} {frame_count}"
                    + " ".join(f"{e}[{s[0]}]" for e, s in zip(c["events"], c["sides"]))
                )
            if r["tcl_errors"]:
                print("   TCLERR", r["tcl_errors"][0][:200])
            print(
                "   traffic", [(t["rc"], t["out"].strip()[:60]) for t in r["traffic"]]
            )
        if "accepted_not_fired" in st:
            print("  accepted-not-fired:", " ".join(st["accepted_not_fired"]))
        for d in st["registry_diffs"]:
            if d["kind"] != "side-narrower":
                print("  DIFF", d)


if __name__ == "__main__":
    main()
