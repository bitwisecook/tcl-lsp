#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Plan Q15 follow-up: does the rule loader's event verdict depend on the number of arguments?

  argmatrix.py plan <out.json>              forms and events to load
  argmatrix.py run <plan.json> <out.json>   load through one tmsh process with `verify`

Every bare command of 21.1-event-matrix.json and every subcommand form of 21.1-subcommand-event-matrix.json is
loaded with 1, 2 and 3 trailing arguments (`x`), inside `if {0} { … }`, in:
  - every event where the zero-argument form was refused or warned (up to 6), and
  - up to 6 events where it was valid (the first events, in sorted order, of the command's own namespace when it has
    namespace events, else the first accepted events).
Context verdicts are recorded as in formmatrix.py; any other error on the line is recorded as `arg-error: <text>`.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

import lab

ROOT = Path(__file__).resolve().parents[4]
RES = ROOT / "scripts/dev/bigip-probes/results"
ARGS = (1, 2, 3)


def plan(out: str) -> None:
    with open(RES / "21.1-event-matrix.json") as source:
        mx = json.load(source)
    with open(RES / "21.1-subcommand-event-matrix.json") as source:
        sm = json.load(source)
    events = sm["events"]
    cmds = mx["commands"]
    bare_bad = {e: {cmds[i]: "invalid" for i in v} for e, v in mx["invalid"].items()}
    for e, v in mx.get("invalid_warn", {}).items():
        for i in v:
            bare_bad.setdefault(e, {})[cmds[i]] = "invalid-warn"
    zero = {}  # form -> {event: verdict} for events measured at zero args
    for c in cmds:
        zero[c] = {
            e: bare_bad.get(e, {}).get(c, "valid") for e in events if e in mx["events"]
        }
    for f in sm["forms"]:
        head = f.split()[0]
        zero[f] = {
            e: sm["not_valid"].get(e, {}).get(f, "valid")
            for e in events
            if not (
                e in mx["events"]
                and head in cmds
                and head in bare_bad.get(e, {})
                and bare_bad[e][head] == "invalid"
            )
        }
    cells = []
    for f, per in sorted(zero.items()):
        bad = sorted(e for e, v in per.items() if v != "valid")[:6]
        ns = f.split("::")[0] if "::" in f else None
        good = sorted(e for e, v in per.items() if v == "valid")
        pref = [e for e in good if ns and e.startswith(ns.upper())] or good
        for e in bad + pref[:6]:
            for n in ARGS:
                cells.append((e, f, n, per[e]))
    with open(out, "w") as destination:
        json.dump({"cells": cells}, destination)
    print(len(zero), "forms;", len(cells), "cells")


def run(planf: str, out: str, chunk: int = 12) -> None:
    with open(planf) as source:
        cells = json.load(source)["cells"]
    by_ev: dict[str, list[tuple[str, int, str]]] = {}
    for e, f, n, z in cells:
        by_ev.setdefault(e, []).append((f, n, z))
    jobs = [
        (e, xs[i : i + chunk])
        for e, xs in by_ev.items()
        for i in range(0, len(xs), chunk)
    ]
    results: list[dict] = []

    def batch(js):
        import io
        import subprocess
        import tarfile

        files, lines = {}, []
        for n, (e, xs) in enumerate(js):
            body = "\n".join(f"    {f}{' x' * k}" for f, k, _ in xs)
            files[f"j{n}.conf"] = (
                f"ltm rule /Common/bnc_rq15a {{\nwhen {e} {{\n  if {{0}} {{\n{body}\n  }}\n}}\n}}\n"
            )
            lines.append(
                f'run util bash -c "echo ===J {n}"\nload sys config merge file /var/tmp/bnc_q15a/j{n}.conf verify'
            )
        buf = io.BytesIO()
        with tarfile.open(fileobj=buf, mode="w") as t:
            for name, txt in list(files.items()) + [
                ("batch.tmsh", "\n".join(lines) + "\n")
            ]:
                data = txt.encode()
                ti = tarfile.TarInfo(name)
                ti.size = len(data)
                t.addfile(ti, io.BytesIO(data))
        subprocess.run(
            [
                *lab.SSH,
                lab.BIGIP,
                "rm -rf /var/tmp/bnc_q15a && mkdir -p /var/tmp/bnc_q15a && tar -C /var/tmp/bnc_q15a -xf -",
            ],
            input=buf.getvalue(),
            check=True,
        )
        r = lab.bigip(
            "cd /var/tmp/bnc_q15a && tmsh -q < batch.tmsh 2>&1; rm -rf /var/tmp/bnc_q15a",
            timeout=3600,
        ).stdout
        parts = re.split(r"^===J (\d+)$", r, flags=re.MULTILINE)
        msgs = {int(parts[i]): parts[i + 1] for i in range(1, len(parts) - 1, 2)}
        retry = []
        for n, (e, xs) in enumerate(js):
            m = msgs.get(n, "")
            if len(m) > 900 and len(xs) > 1:
                retry.extend((e, [x]) for x in xs)
                continue
            got = ["valid"] * len(xs)
            for line, kind, text in re.findall(
                r"bnc_rq15a:(\d+): (error|warning): \[([^\]]*)\]", m
            ):
                i = int(line) - 3
                if not 0 <= i < len(xs):
                    continue
                if "not valid in" in text or "badEventContext" in text:
                    got[i] = "invalid" if kind == "error" else "invalid-warn"
                elif kind == "error" and got[i] == "valid":
                    got[i] = "arg-error: " + text
            if "were not caught before" in m:
                for line in re.findall(r"bnc_rq15a:(\d+): warning", m):
                    i = int(line) - 3
                    if 0 <= i < len(xs) and got[i] == "valid":
                        got[i] = "invalid-warn"
            # an error the loader reports without a line number (or once for the rule) leaves the chunk unattributed
            if (
                m.strip()
                and "error" in m
                and all(g == "valid" for g in got)
                and len(xs) > 1
            ):
                retry.extend((e, [x]) for x in xs)
                continue
            for (f, k, z), g in zip(xs, got):
                results.append(
                    {
                        "event": e,
                        "form": f,
                        "args": k,
                        "zero": z,
                        "verdict": g,
                        **(
                            {"raw": m.strip()[:400]}
                            if len(xs) == 1 and m.strip() and g == "valid"
                            else {}
                        ),
                    }
                )
        return retry

    for i in range(0, len(jobs), 400):
        retry = batch(jobs[i : i + 400])
        while retry:
            retry = batch(retry[:400]) + retry[400:]
        print(min(i + 400, len(jobs)), "/", len(jobs), flush=True)
        with open(out, "w") as destination:
            json.dump(results, destination)
    with open(out, "w") as destination:
        json.dump(results, destination)
    print("rule absent afterwards:", not lab.exists("ltm rule", "/Common/bnc_rq15a"))


if __name__ == "__main__":
    {"plan": lambda: plan(sys.argv[2]), "run": lambda: run(sys.argv[2], sys.argv[3])}[
        sys.argv[1]
    ]()
