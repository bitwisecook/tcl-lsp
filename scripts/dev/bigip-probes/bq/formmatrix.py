#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Plan Q15: the rule loader's event verdict per registry invocation form (not just per bare command).

  formmatrix.py plan <out.json>      subcommand forms (multi-word instantiations of every synopsis) from rust/tcl-lib-irules/src/*.rs, events accepted by the
                                      21.1 loader (evidence/bigip/irule-event-set-21.1.md), bare verdicts from
                                      scripts/dev/bigip-probes/results/21.1-event-matrix.json
  formmatrix.py run <plan.json> <out.json>   load the chunks with `verify` through one tmsh process on the appliance

The loader numbers the rule from `when` as line 1, so the first form in a chunk is line 3.
Each form is instantiated as its command plus the literal subcommand words of its synopsis, placed inside
`if {0} { … }` so nothing executes. Only cells whose bare command the 21.1 matrix calls valid are measured; a form of a
bare-invalid command is not loaded. mcpd cuts its message near 1 KB, so a chunk whose message reaches that length is
re-run one form per rule.
"""

from __future__ import annotations

import glob
import json
import re
import sys
from pathlib import Path

import lab

ROOT = Path(__file__).resolve().parents[4]
PLACEHOLDER = re.compile(r"^[<?(\[]|^[A-Z][A-Z0-9_]*[)?*+]*$|^-")


def instantiate(syn: str) -> str:
    words = []
    for tok in syn.split():
        tok = tok.strip()
        if PLACEHOLDER.search(tok) or "|" in tok:
            break
        tok = tok.strip("'\"")
        words.append(tok)
    return " ".join(words)


def plan(out: str) -> None:
    forms = {}
    for f in sorted(glob.glob(str(ROOT / "rust/tcl-lib-irules/src/*.rs"))):
        # Every synopsis: FormSpec rows and the per-subcommand rows. Only multi-word instantiations are kept; the
        # bare command of each is already in 21.1-event-matrix.json.
        with open(f) as source:
            contents = source.read()
        for m in re.finditer(r'synopsis:\s*"((?:[^"\\]|\\.)*)"', contents):
            syn = m.group(1).encode().decode("unicode_escape")
            inst = instantiate(syn)
            if inst and len(inst.split()) > 1:
                forms.setdefault(inst, []).append(syn)
    ev_doc = (ROOT / "evidence/bigip/irule-event-set-21.1.md").read_text()
    accepted = ev_doc.split("Accepted:")[1].split("```text")[1].split("```")[0].split()
    with open(
        ROOT / "scripts/dev/bigip-probes/results/21.1-event-matrix.json"
    ) as _json_stream:
        mx = json.load(_json_stream)
    cmds = mx["commands"]
    invalid = {e: {cmds[i] for i in v} for e, v in mx["invalid"].items()}
    cells = []
    for e in accepted:
        for inst in sorted(forms):
            head = inst.split()[0]
            if e in mx["events"] and head in cmds and head in invalid.get(e, set()):
                continue
            cells.append((e, inst))
    with open(out, "w") as destination:
        json.dump(
            {"forms": forms, "events": accepted, "cells": cells}, destination, indent=0
        )
    print(
        len(forms),
        "instantiated forms;",
        len(accepted),
        "events;",
        len(cells),
        "cells to load",
    )


def run(planf: str, out: str, chunk: int = 12) -> None:
    with open(planf) as _json_stream:
        p = json.load(_json_stream)
    by_ev: dict[str, list[str]] = {}
    for e, inst in p["cells"]:
        by_ev.setdefault(e, []).append(inst)
    jobs = []
    for e, insts in by_ev.items():
        for i in range(0, len(insts), chunk):
            jobs.append((e, insts[i : i + chunk]))
    results: dict[str, dict[str, str]] = {}

    def batch(js):
        files, lines = {}, []
        for n, (e, insts) in enumerate(js):
            body = "\n".join(f"    {x}" for x in insts)
            files[f"j{n}.conf"] = (
                f"ltm rule /Common/bnc_rq15 {{\nwhen {e} {{\n  if {{0}} {{\n{body}\n  }}\n}}\n}}\n"
            )
            lines.append(
                f'run util bash -c "echo ===J {n}"\nload sys config merge file /var/tmp/bnc_q15/j{n}.conf verify'
            )
        import io
        import tarfile

        buf = io.BytesIO()
        with tarfile.open(fileobj=buf, mode="w") as t:
            for name, txt in list(files.items()) + [
                ("batch.tmsh", "\n".join(lines) + "\n")
            ]:
                data = txt.encode()
                ti = tarfile.TarInfo(name)
                ti.size = len(data)
                t.addfile(ti, io.BytesIO(data))
        import subprocess

        subprocess.run(
            [
                *lab.SSH,
                lab.BIGIP,
                "rm -rf /var/tmp/bnc_q15 && mkdir -p /var/tmp/bnc_q15 && tar -C /var/tmp/bnc_q15 -xf -",
            ],
            input=buf.getvalue(),
            check=True,
        )
        r = lab.bigip(
            "cd /var/tmp/bnc_q15 && tmsh -q < batch.tmsh 2>&1; rm -rf /var/tmp/bnc_q15",
            timeout=3600,
        ).stdout
        parts = re.split(r"^===J (\d+)$", r, flags=re.MULTILINE)
        msgs = {int(parts[i]): parts[i + 1] for i in range(1, len(parts) - 1, 2)}
        retry = []
        for n, (e, insts) in enumerate(js):
            m = msgs.get(n, "")
            if len(m) > 900 and len(insts) > 1:
                retry.extend((e, [x]) for x in insts)
                continue
            res = results.setdefault(e, {})
            for x in insts:
                res[x] = "valid"
            for line, kind, text in re.findall(
                r"bnc_rq15:(\d+): (error|warning): \[([^\]]*)\]", m
            ):
                idx = int(line) - 3
                if 0 <= idx < len(insts) and (
                    "not valid in" in text or "badEventContext" in text
                ):
                    res[insts[idx]] = "invalid" if kind == "error" else "invalid-warn"
            if "were not caught before" in m:
                for line in re.findall(r"bnc_rq15:(\d+): warning", m):
                    idx = int(line) - 3
                    if 0 <= idx < len(insts) and res[insts[idx]] == "valid":
                        res[insts[idx]] = "invalid-warn"
        return retry

    for i in range(0, len(jobs), 400):
        retry = batch(jobs[i : i + 400])
        while retry:
            retry = batch(retry[:400]) + retry[400:]
        print(i + 400, "/", len(jobs), flush=True)
        with open(out, "w") as _json_stream:
            json.dump(results, _json_stream)
    with open(out, "w") as _json_stream:
        json.dump(results, _json_stream)
    print("rule absent afterwards:", not lab.exists("ltm rule", "/Common/bnc_rq15"))


if __name__ == "__main__":
    {"plan": lambda: plan(sys.argv[2]), "run": lambda: run(sys.argv[2], sys.argv[3])}[
        sys.argv[1]
    ]()
