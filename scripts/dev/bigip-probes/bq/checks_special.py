#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""The BIGIP-NAME checks whose snippets are not the standard RULE_INIT harness: two-rule, traffic, load-only and DNS
checks in TMM. Each tcl block of the check runs as written: an `ltm rule` stanza is merged as is, a bare `when`/`proc`
block is wrapped in `ltm rule /Common/bnc_rNNN` (suffix a, b, … for several). Run: checks_special.py [ID ...]"""

from __future__ import annotations

import json
import re
import sys
import time

import lab
from checks import RUNS, sections

V = "http://192.168.9.24:19912"
GET = f"curl -sS -m5 -w ' HTTP=%{{http_code}}\\n' -H 'Host: bnc.example' {V}/x"
SPREAD = f"for i in $(seq 1 16); do curl -s -m3 -o /dev/null {V}/s$i; done"

# check id -> how to run: attach (virtual server with traffic), profiles, pool, traffic per block
CFG = {
    "BIGIP-NAME-046": {"attach": False},
    "BIGIP-NAME-047": {
        "attach": True,
        "attach_rule": "/Common/bnc_r47",
        "traffic": [GET],
    },
    "BIGIP-NAME-049": {"attach": True, "traffic": [SPREAD]},
    "BIGIP-NAME-052": {"attach": True, "traffic": [GET]},
    "BIGIP-NAME-054": {"attach": True, "traffic": [GET]},
    "BIGIP-NAME-056": {"attach": True, "traffic": [GET]},
    "BIGIP-NAME-057": {"attach": False, "separate": True},
    "BIGIP-NAME-058": {"attach": True, "traffic": [GET]},
    "BIGIP-NAME-070": {"attach": True, "traffic": [GET]},
    "BIGIP-NAME-071": {
        "attach": True,
        "separate": True,
        "per_block": [
            {
                "traffic": [
                    GET,
                    f"curl -sS -m5 -w ' HTTP=%{{http_code}}\\n' --data-binary 0123456789 {V}/post",
                ]
            },
            {"traffic": [GET], "pool": True},
            {
                "dns": True,
                "traffic": [
                    "dig +time=2 +tries=1 @192.168.9.24 -p 19912 bnq71.example A | grep -E 'status|ANSWER SECTION|^bnq71' || true"
                ],
            },
        ],
    },
    "BIGIP-NAME-072": {
        "attach": True,
        "pool": True,
        "traffic": [
            f"curl -sS -m5 -o /dev/null -w '%{{http_code}} ' {V}/k1 {V}/k2; echo",
            f"curl -sS -m5 -o /dev/null -w '%{{http_code}}\\n' {V}/new",
        ],
    },
    "BIGIP-NAME-073": {"attach": True, "pool": True, "traffic": [GET]},
    "BIGIP-NAME-074": {"attach": True, "pool": True, "traffic": [GET]},
}


def blocks_of(sec: str) -> list[str]:
    return re.findall(r"```tcl\n(.*?)```", sec, re.DOTALL)


def as_conf(cid: str, block: str, suffix: str = "") -> tuple[str, list[str]]:
    if re.match(r"\s*ltm rule ", block):
        names = re.findall(r"^ltm rule (\S+) \{", block, re.MULTILINE)
        return block if block.endswith("\n") else block + "\n", names
    name = f"/Common/bnc_r{cid[-3:].lstrip('0')}{suffix}"
    return f"ltm rule {name} {{\n{block.rstrip()}\n}}\n", [name]


def run(cid: str, sec: str) -> dict:
    cfg = CFG[cid]
    blocks = blocks_of(sec)
    runs = []
    groups = (
        [[(i, b)] for i, b in enumerate(blocks)]
        if cfg.get("separate")
        else [list(enumerate(blocks))]
    )
    for gi, grp in enumerate(groups):
        bcfg = (
            (cfg.get("per_block") or [{}] * len(groups))[gi]
            if cfg.get("per_block")
            else {}
        )
        conf, names = "", []
        for i, b in grp:
            c, n = as_conf(
                cid,
                b,
                chr(ord("a") + i)
                if len(blocks) > 1 and not re.match(r"\s*ltm rule ", b)
                else "",
            )
            conf += c
            names += n
        tag = f"BNC|{cid}"
        objs = [
            ("ltm virtual", "/Common/bnc_vs"),
            *[("ltm rule", n) for n in reversed(names)],
        ]
        lab.require_absent(*objs)
        res = {"script": conf, "load": [], "traffic": [], "names": names}
        pool = bcfg.get("pool", cfg.get("pool", False))
        try:
            if pool:
                lab.ensure_backend()
                lab.load(lab.POOL_CONF)
            mark = lab.log_mark()
            rc, out = lab.load(conf)
            res["load"].append({"rc": rc, "out": out})
            attach = cfg.get("attach") and rc == 0
            if attach:
                rules = [cfg.get("attach_rule")] if cfg.get("attach_rule") else names
                if bcfg.get("dns"):
                    vs = (
                        f"ltm virtual /Common/bnc_vs {{\n destination {lab.VIP}:19912\n mask 255.255.255.255\n ip-protocol udp\n"
                        f" profiles {{ udp {{}} dns {{}} }}\n rules {{ {' '.join(rules)} }}\n}}\n"
                    )
                else:
                    vs = lab.vs_conf(rules, pool=pool)
                rc2, out2 = lab.load(vs)
                res["load"].append({"rc": rc2, "out": out2, "what": "virtual"})
                if rc2 == 0:
                    for cmd in bcfg.get("traffic", cfg.get("traffic", [])):
                        t = lab.client(cmd)
                        res["traffic"].append(
                            {
                                "cmd": cmd,
                                "rc": t.returncode,
                                "out": t.stdout,
                                "err": t.stderr,
                            }
                        )
            time.sleep(2)
            res["log"] = sorted(
                {l[l.find("BNC|") :] for l in lab.log_since(mark, tag)}, key=lambda s: s
            )
            res["errors"] = [
                l[l.find("TCL error") :]
                for l in lab.log_since(mark, "TCL error")
                if any(n.split("/")[-1] in l for n in names)
            ]
        finally:
            res["cleanup"] = lab.delete(*objs, ("ltm pool", "/Common/bnc_pool"))
        runs.append(res)
    return {"id": cid, "runs": runs}


def main() -> int:
    secs = sections()
    for cid in sys.argv[1:] or list(CFG):
        r = run(cid, secs[cid])
        (RUNS / f"check-{cid}.json").write_text(json.dumps(r, indent=1))
        print("==", cid)
        for x in r["runs"]:
            for ld in x["load"]:
                if ld["rc"]:
                    print(
                        "  LOAD",
                        ld.get("what", ""),
                        ld["rc"],
                        " ".join(
                            l for l in ld["out"].splitlines() if "error" in l.lower()
                        )[:300],
                    )
            for t in x["traffic"]:
                print("  T", t["rc"], (t["out"] + t["err"]).strip()[:150])
            for l in [
                l
                for l in x["log"]
                if "|tmm1|" not in l and "|tmm2|" not in l and "|tmm3|" not in l
            ][:14]:
                print("  ", l[:220])
            for e in x["errors"][:3]:
                print("  ERR", e[:200])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
