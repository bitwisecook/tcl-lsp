#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""BIGIP-NAME-060 to 069: the tmsh-hosted checks. A `cli script` stanza runs as written (`tmsh run cli script`); where
the check also names iApp and iCall, its `bnc_obs` runs through checks.run_iapp/run_icall. An iApp template stanza runs
as written except that `tmsh::log err "BNC|…"` becomes an append to a file under /var/tmp (scriptd throttles the log);
its own service stanza is merged with it and `execute-action definition` runs the implementation."""

from __future__ import annotations

import json
import re
import sys
import time
import uuid

import checks
import lab
from checks import RUNS, obs_parts, sections

ARGS = {"BIGIP-NAME-063": 'one "two words"'}


def run_cli_stanza(cid, block):
    name = re.search(r"^cli script (\S+) \{", block, re.MULTILINE).group(1)
    lab.require_absent(("cli script", name))
    res = {"context": "cli", "script": block}
    try:
        rc, out = lab.load(block)
        res["load"] = [{"rc": rc, "out": out}]
        if rc == 0:
            r = lab.bigip(
                f'tmsh -q run cli script {name} {ARGS.get(cid, "")} 2>&1; echo "rc=$?"'
            )
            lines = r.stdout.rstrip().splitlines()
            res["run_rc"], res["stdout"] = lines[-1], lines[:-1]
            res["invocation"] = (
                f"tmsh run cli script {name} {ARGS.get(cid, '')}".strip()
            )
    finally:
        res["cleanup"] = lab.delete(("cli script", name))
    return res


def run_iapp_stanza(cid, block):
    outfile = f"/var/tmp/bnc_chk_{uuid.uuid4().hex[:8]}.out"
    adapted = re.sub(
        r'tmsh::log err "(BNC\|[^"]*)"',
        lambda m: (
            f'set bnc_f [open {outfile} a]; puts $bnc_f "{m.group(1)}"; close $bnc_f'
        ),
        block,
    )
    tname = re.search(r"^sys application template (\S+) \{", block, re.MULTILINE).group(
        1
    )
    sname = re.search(r"^sys application service (\S+) \{", block, re.MULTILINE).group(
        1
    )
    lab.require_absent(
        ("sys application service", sname), ("sys application template", tname)
    )
    res = {"context": "iapp", "script": adapted, "adapted_from_doc": True}
    try:
        rc, out = lab.load(adapted)
        res["load"] = [{"rc": rc, "out": out}]
        if rc == 0:
            r = lab.bigip(
                f'tmsh -q modify sys application service {sname} execute-action definition 2>&1; echo "rc=$?"'
            )
            res["run_rc"] = r.stdout.strip().splitlines()[-1]
            res["run_out"] = "\n".join(r.stdout.strip().splitlines()[:-1])
            time.sleep(1)
            res["log"] = lab.bigip(f"cat {outfile} 2>/dev/null").stdout.splitlines()
    finally:
        lab.bigip(f"rm -f {outfile}")
        res["cleanup"] = lab.delete(
            ("sys application service", sname), ("sys application template", tname)
        )
    return res


def main() -> int:
    secs = sections()
    ids = sys.argv[1:] or [
        f"BIGIP-NAME-0{n}" for n in (60, 61, 62, 63, 64, 65, 66, 67, 69)
    ]
    for cid in ids:
        sec = secs[cid]
        env = re.search(r"\*\*Environments\.\*\*\s*(.*)", sec).group(1)
        block = re.findall(r"```tcl\n(.*?)```", sec, re.DOTALL)[0]
        out = {"id": cid, "env": env}
        if block.startswith("cli script"):
            out["cli"] = run_cli_stanza(cid, block)
            p = obs_parts(block)
            if p and "iApp" in env:
                out["iapp"] = checks.run_iapp(cid, p[1], p[2])
            if p and "iCall" in env:
                out["icall"] = checks.run_icall(cid, p[1], p[2])
        else:
            out["iapp"] = run_iapp_stanza(cid, block)
        (RUNS / f"check-{cid}.json").write_text(json.dumps(out, indent=1))
        print("==", cid)
        for k in ("cli", "iapp", "icall"):
            v = out.get(k)
            if v:
                print(
                    " ",
                    k,
                    v["load"][0]["rc"],
                    v.get("run_rc") or v.get("create_rc"),
                    (v.get("stdout") or v.get("log") or v.get("log_create") or [])[:9],
                )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
