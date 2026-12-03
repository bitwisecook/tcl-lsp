#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Run the BIGIP-NAME-NNN harness checks of docs/work/name-handling/bigip-name-checks.md (section 4).

Standard checks (a complete TMM `RULE_INIT` body holding `bnc_id`/`bnc_obs`) run as written in TMM, and the same
`bnc_obs` runs through the section 2 wrappers in a `cli script`, an iApp implementation, iCall and on-box tclsh 8.4.
iApp and iCall write their `BNC|` lines to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles
that log after a few lines per invocation.

  checks.py run [ID ...]      raw results to $BQ_RUNS/check-<ID>.json
"""

from __future__ import annotations

import json
import os
import re
import sys
import time
import uuid
from pathlib import Path

import lab

ROOT = Path(__file__).resolve().parents[4]
DOC = ROOT / "docs/work/name-handling/bigip-name-checks.md"
RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
WIPE = (
    "set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] "
    "{rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}"
)


def sections() -> dict[str, str]:
    t = DOC.read_text()
    parts = re.split(r"\n#### (BIGIP-NAME-\d{3}) — ", t)
    out = {}
    for i in range(1, len(parts), 2):
        out[parts[i]] = parts[i + 1].split("\n### ")[0].split("\n## ")[0]
    return out


def obs_parts(block: str) -> tuple[str, str, str] | None:
    """(bnc_id, the exact text between `set bnc_obs {` + newline and its closing line, mode)."""
    m = re.search(r"set bnc_id (\S+)\n", block)
    i = block.find("set bnc_obs {\n")
    if not m or i < 0:
        return None
    j = i + len("set bnc_obs {\n")
    depth, k = 1, j
    while depth:
        c = block[k]
        if c == "\\":
            k += 2
            continue
        depth += {"{": 1, "}": -1}.get(c, 0)
        k += 1
    body = block[j : k - 1]
    body = (
        body[: body.rstrip(" ").rfind("\n") + 1]
        if body.rstrip(" ").endswith("\n")
        else body
    )
    mode = "frame" if "catch {eval $bnc_s}" in block else "global"
    return m.group(1), body, mode


def run_line(mode: str) -> str:
    return "uplevel #0 $bnc_s" if mode == "global" else "eval $bnc_s"


def cli_script(name: str, cid: str, body: str, mode: str) -> str:
    return (
        f"cli script {name} {{\nproc script::run {{}} {{\n    set bnc_id {cid}\n    set bnc_obs {{\n{body}    }}\n"
        f"    {WIPE}\n    catch {{uplevel #0 $bnc_w}}\n    foreach {{bnc_l bnc_s}} $bnc_obs {{\n"
        f"        set bnc_rc [catch {{{run_line(mode)}}} bnc_r]; regsub -all {{[\\r\\n]+}} $bnc_r {{ / }} bnc_r\n"
        f'        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"\n    }}\n    catch {{uplevel #0 $bnc_w}}\n}}\n}}\n'
    )


def scriptd_body(ctx: str, cid: str, body: str, mode: str, outfile: str) -> str:
    return (
        f"set bnc_id {cid}\nset bnc_obs {{\n{body}}}\n{WIPE}\ncatch {{uplevel #0 $bnc_w}}\n"
        f"foreach {{bnc_l bnc_s}} $bnc_obs {{\n    set bnc_rc [catch {{{run_line(mode)}}} bnc_r]; regsub -all {{[\\r\\n]+}} $bnc_r {{ / }} bnc_r\n"
        f'    set bnc_f [open {outfile} a]; puts $bnc_f "BNC|$bnc_id|{ctx}|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f\n}}\n'
        "catch {uplevel #0 $bnc_w}\n"
    )


def tclsh_script(cid: str, body: str, mode: str) -> str:
    return (
        f"set bnc_id {cid}\nset bnc_obs {{\n{body}}}\nforeach {{bnc_l bnc_s}} $bnc_obs {{\n"
        f"    set bnc_rc [catch {{{run_line(mode)}}} bnc_r]; regsub -all {{[\\r\\n]+}} $bnc_r {{ / }} bnc_r\n"
        '    puts "BNC|$bnc_id|tclsh|$bnc_l|$bnc_rc|$bnc_r"\n}\n'
    )


def tmm_rule(cid: str, block: str) -> dict:
    name = "/Common/bnc_r" + cid[-3:].lstrip("0")
    script = f"ltm rule {name} {{\n{block.rstrip()}\n}}\n"
    lab.require_absent(("ltm rule", name))
    res = {"context": "tmm", "script": script}
    try:
        mark = lab.log_mark()
        rc, out = lab.load(script)
        res["load"] = [{"rc": rc, "out": out}]
        time.sleep(2)
        res["log"] = sorted(
            {l[l.find("BNC|") :] for l in lab.log_since(mark, f"BNC|{cid}|")}
        )
    finally:
        res["cleanup"] = lab.delete(("ltm rule", name))
    return res


def run_cli(cid, body, mode, args=""):
    name = "/Common/bnc_c" + cid[-3:].lstrip("0")
    script = cli_script(name, cid, body, mode)
    lab.require_absent(("cli script", name))
    res = {"context": "cli", "script": script}
    try:
        rc, out = lab.load(script)
        res["load"] = [{"rc": rc, "out": out}]
        if rc == 0:
            r = lab.bigip(f'tmsh -q run cli script {name} {args} 2>&1; echo "rc=$?"')
            lines = r.stdout.rstrip().splitlines()
            res["run_rc"], res["stdout"] = lines[-1], lines[:-1]
    finally:
        res["cleanup"] = lab.delete(("cli script", name))
    return res


def run_iapp(cid, body, mode, presentation="", create_args=""):
    n = cid[-3:].lstrip("0")
    name, svc = f"/Common/bnc_a{n}", f"bnc_a{n}_svc"
    outfile = f"/var/tmp/bnc_chk_{uuid.uuid4().hex[:8]}.out"
    impl = scriptd_body("iapp", cid, body, mode, outfile)
    script = (
        f"sys application template {name} {{\n  actions {{ definition {{\n    implementation {{\n{impl}    }}\n"
        f"    presentation {{\n{presentation}    }}\n  }} }}\n}}\n"
    )
    svc_path = f"/Common/{svc}.app/{svc}"
    lab.require_absent(
        ("sys application service", svc_path), ("sys application template", name)
    )
    res = {
        "context": "iapp",
        "script": script,
        "create": f"tmsh create sys application service {svc} template {name} {create_args}".strip(),
    }
    try:
        rc, out = lab.load(script)
        res["load"] = [{"rc": rc, "out": out}]
        if rc == 0:
            r = lab.bigip(
                f'cd /Common; tmsh -q create sys application service {svc} template {name} {create_args} 2>&1; echo "rc=$?"'
            )
            res["create_rc"] = r.stdout.strip().splitlines()[-1]
            res["create_out"] = "\n".join(r.stdout.strip().splitlines()[:-1])
            res["log_create"] = lab.bigip(
                f"cat {outfile} 2>/dev/null"
            ).stdout.splitlines()
    finally:
        lab.bigip(f"rm -f {outfile}")
        res["cleanup"] = lab.delete(
            ("sys application service", svc_path), ("sys application template", name)
        )
    return res


def run_icall(cid, body, mode):
    n = cid[-3:].lstrip("0")
    name, h = f"/Common/bnc_i{n}", f"/Common/bnc_i{n}_h"
    ev = "BNC_I" + n
    outfile = f"/var/tmp/bnc_chk_{uuid.uuid4().hex[:8]}.out"
    text = scriptd_body("icall", cid, body, mode, outfile)
    script = (
        f"sys icall script {name} {{\n  definition {{\n{text}  }}\n}}\n"
        f"sys icall handler triggered {h} {{\n  script {name}\n  subscriptions {{ run {{ event-name {ev} }} }}\n}}\n"
    )
    lab.require_absent(("sys icall script", name), ("sys icall handler triggered", h))
    res = {"context": "icall", "script": script}
    try:
        rc, out = lab.load(script)
        res["load"] = [{"rc": rc, "out": out}]
        if rc == 0:
            lab.bigip(f"tmsh -q generate sys icall event {ev} context none")
            for _ in range(10):
                time.sleep(2)
                lines = lab.bigip(f"cat {outfile} 2>/dev/null").stdout.splitlines()
                if lines and len(lines) >= body.count("{") // 2:
                    break
            time.sleep(2)
            res["log"] = lab.bigip(f"cat {outfile} 2>/dev/null").stdout.splitlines()
    finally:
        lab.bigip(f"rm -f {outfile}")
        res["cleanup"] = lab.delete(
            ("sys icall handler triggered", h), ("sys icall script", name)
        )
    return res


def run_tclsh(cid, body, mode):
    script = tclsh_script(cid, body, mode)
    path = f"/var/tmp/bnc_t{uuid.uuid4().hex[:6]}.tcl"
    lab.bigip(f"cat > {path}", stdin=script)
    r = lab.bigip(f'/usr/bin/tclsh8.4 {path} 2>&1; echo "rc=$?"; rm -f {path}')
    lines = r.stdout.rstrip().splitlines()
    return {
        "context": "tclsh8.4",
        "script": script,
        "run_rc": lines[-1],
        "stdout": lines[:-1],
    }


def standard(cid: str, sec: str) -> dict | None:
    blocks = re.findall(r"```tcl\n(.*?)```", sec, re.DOTALL)
    blk = next(
        (b for b in blocks if "set bnc_obs" in b and re.match(r"\s*when RULE_INIT", b)),
        None,
    )
    if not blk:
        return None
    p = obs_parts(blk)
    if not p:
        return None
    _, body, mode = p
    env = (re.search(r"\*\*Environments\.\*\*\s*(.*)", sec) or [None, ""])[1]
    out = {"id": cid, "mode": mode, "env": env, "tmm": tmm_rule(cid, blk)}
    if "cli" in env:
        out["cli"] = run_cli(cid, body, mode)
    if "iApp" in env:
        out["iapp"] = run_iapp(cid, body, mode)
    if "iCall" in env:
        out["icall"] = run_icall(cid, body, mode)
    out["tclsh8.4"] = run_tclsh(cid, body, mode)
    return out


def main() -> int:
    secs = sections()
    ids = sys.argv[2:] if len(sys.argv) > 2 else sorted(secs)
    RUNS.mkdir(parents=True, exist_ok=True)
    for cid in ids:
        r = standard(cid, secs[cid])
        if r is None:
            print("skip (not standard):", cid)
            continue
        (RUNS / f"check-{cid}.json").write_text(json.dumps(r, indent=1))
        tl = [l for l in r["tmm"].get("log", []) if "|tmm0|" in l]
        print(
            "==",
            cid,
            r["mode"],
            "tmm-load",
            r["tmm"]["load"][0]["rc"],
            "lines",
            len(tl),
            {
                k: (len(v.get("stdout") or v.get("log") or v.get("log_create") or []))
                for k, v in r.items()
                if isinstance(v, dict) and k != "tmm"
            },
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
