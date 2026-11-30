#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Measure how BIG-IP processes each iRule command's arguments, at load time and at run time.

Input: the rule checker's grammar (one signature per form, in the checker's notation: `[…]` optional, `(a | b)` choice,
`{…}*` repeated set, `X ...` repetition, `UPPER` placeholder) and its macro table (placeholder -> base type and
validator). Both are extracted from libtclCheck_tcl and kept outside this repository; pass their paths with
--grammar/--macros. Nothing from them is written here except command names, the generated calls and the appliance's
own messages.

For each form a generator builds calls: the minimal valid call (required parts only, each placeholder given a value of
its type), each optional part added, each choice alternative, a wrong-type value per validated placeholder, a missing
final required argument and one extra argument. Each call is then
  loader:  loaded literally inside `when EVENT { if {0} { CALL } }` with `tmsh load … verify` (one call per rule), and
  runtime: run in that event on a real connection through `eval` (which the loader does not check), result or error
           logged.

Usage: argspec.py --grammar G --macros M --event HTTP_REQUEST --profiles 'tcp {} http {}' CMD [CMD ...] > out.json
"""

from __future__ import annotations

import argparse
import io
import itertools
import json
import re
import subprocess
import sys
import tarfile

import lab

# ---------------------------------------------------------------- signature parsing


def tokenize(sig: str) -> list[str]:
    return re.findall(r"\.\.\.|'[^']*'|[\[\](){}|*]|[^\s\[\](){}|*']+", sig)


def parse(tokens: list[str]):
    """Node: ("seq", [nodes]) | ("opt", node) | ("alt", [nodes]) | ("rep", node) | ("lit", w) | ("ph", NAME) | ("more", node)."""
    pos = 0

    def seq(stop):
        nonlocal pos
        items = [[]]
        while pos < len(tokens) and tokens[pos] not in stop:
            t = tokens[pos]
            if t == "|":
                pos += 1
                items.append([])
                continue
            pos += 1
            if t == "[":
                n = ("opt", seq({"]"}))
                pos += 1
            elif t == "(":
                n = seq({")"})
                pos += 1
            elif t == "{":
                n = seq({"}"})
                pos += 1
                if pos < len(tokens) and tokens[pos] == "*":
                    pos += 1
                    n = ("rep", n)
            elif t == "...":
                if items[-1]:
                    items[-1][-1] = ("more", items[-1][-1])
                continue
            elif re.fullmatch(r"[A-Z][A-Z0-9_]*", t):
                n = ("ph", t)
            else:
                n = ("lit", t.strip("'"))
            items[-1].append(n)
        alts = [("seq", i) for i in items]
        return alts[0] if len(alts) == 1 else ("alt", alts)

    return seq(set())


# ---------------------------------------------------------------- values per type

GOOD = {"ANY_CHARS": "abc", "NONNEGATIVE_INTEGER": "5", "UNSIGNED_INT": "5", "INTEGER": "5", "BOOLEAN": "1",
        "IP_ADDR": "10.1.2.3", "PORT": "80", "TIMEOUT": "10", "LENGTH": "4", "OFFSET": "0", "INDEX": "0",
        "HTTP_HEADER_NAME": "X-Bq", "HEADER_NAME": "X-Bq", "HTTP_HEADER_VALUE": "v1", "HEADER_VALUE": "v1",
        "COOKIE_NAME": "bqc", "URI_STRING": "/a/b.html?x=1&y=2", "HTTP_STATUS_CODE": "200", "STATUS_CODE": "200",
        "VALUE": "v1", "NAME": "bqn", "KEY": "bqk", "CONTENT": "body", "IP_ADDR_MASK": "10.0.0.0/8",
        "IP_MASK": "255.0.0.0", "BINARY_FIELD": "abcd", "PARAMETER_NAME": "x", "ATTRIBUTE": "path", "DEPTH": "1",
        "START": "1", "END": "2"}


def value_for(ph: str, cmd: str, macros: dict) -> tuple[str, str | None, str]:
    """(good value, bad value or None, type description) for a placeholder."""
    m = macros.get(f"{cmd}_{ph}") or macros.get(ph) or {}
    base, chk = m.get("base", ""), m.get("check", "")
    good, bad = GOOD.get(ph) or GOOD.get(base) or "abc", None
    if "jet_checkIntRange" in chk:
        lo_hi = re.findall(r"-?\d+", chk)
        if len(lo_hi) >= 2:
            good, bad = lo_hi[0], str(int(lo_hi[1]) + 1)
        else:
            good, bad = "5", "x"
    elif "jet_checkIpAddress" in chk or base == "IP_ADDR":
        good, bad = "10.1.2.3", "not-an-ip"
    elif "jet_checkIpPort" in chk:
        good, bad = "80", "70000"
    elif "jet_checkBoolean" in chk or base == "BOOLEAN":
        good, bad = "1", "maybe"
    elif base in ("NONNEGATIVE_INTEGER", "UNSIGNED_INT", "INTEGER"):
        bad = "x"
    return good, bad, " ".join(x for x in (base, chk) if x) or "untyped"


# ---------------------------------------------------------------- case generation


def minimal(n, cmd, macros):
    k = n[0]
    if k == "seq":
        return [w for c in n[1] for w in minimal(c, cmd, macros)]
    if k in ("opt", "rep"):
        return []
    if k == "alt":
        return minimal(n[1][0], cmd, macros)
    if k == "more":
        return minimal(n[1], cmd, macros)
    if k == "lit":
        return [n[1]]
    return [value_for(n[1], cmd, macros)[0]]


def variants(n, cmd, macros, path=""):
    """Yield (label, words) alternatives for the node, each a single change from minimal."""
    k = n[0]
    if k == "seq":
        base = [minimal(c, cmd, macros) for c in n[1]]
        for i, c in enumerate(n[1]):
            for lab_, words in variants(c, cmd, macros, f"{path}.{i}"):
                yield lab_, [w for j, b in enumerate(base) for w in (words if j == i else b)]
    elif k in ("opt", "rep"):
        inner = n[1]
        for lab_, words in [("present", minimal(inner, cmd, macros))] + list(variants(inner, cmd, macros, path)):
            yield f"{path} {k}:{lab_}", words
    elif k == "alt":
        for i, a in enumerate(n[1]):
            yield f"{path} alt{i}", minimal(a, cmd, macros)
            for lab_, words in variants(a, cmd, macros, f"{path}.a{i}"):
                yield lab_, words
    elif k == "more":
        m = minimal(n[1], cmd, macros)
        yield f"{path} repeat", m + m
    elif k == "ph":
        good, bad, typ = value_for(n[1], cmd, macros)
        if bad is not None:
            yield f"{path} {n[1]}=bad({typ})", [bad]


def cases(cmd: str, sig: str, macros: dict) -> list[dict]:
    tree = parse(tokenize(sig))
    base = minimal(tree, cmd, macros)
    out = [{"label": "minimal", "args": base}]
    for lab_, words in itertools.islice(variants(tree, cmd, macros), 60):
        out.append({"label": lab_.strip(), "args": words})
    req = [w for w in base]
    if req:
        out.append({"label": "missing-last", "args": req[:-1]})
    out.append({"label": "extra", "args": base + ["bqextra"]})
    seen, uniq = set(), []
    for c in out:
        key = tuple(c["args"])
        if key not in seen:
            seen.add(key)
            uniq.append(c)
    return uniq


# ---------------------------------------------------------------- measuring


def tcl_word(w: str) -> str:
    return w if re.fullmatch(r"[A-Za-z0-9_.:/?&=*-]+", w) else "{" + w + "}"


def loader(event: str, calls: list[str]) -> list[dict]:
    files, lines = {}, []
    for i, c in enumerate(calls):
        files[f"j{i}.conf"] = f"ltm rule /Common/bnc_ras {{\nwhen {event} {{\n  if {{0}} {{\n    {c}\n  }}\n}}\n}}\n"
        lines.append(f'run util bash -c "echo ===J {i}"\nload sys config merge file /var/tmp/bnc_ras/j{i}.conf verify')
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as t:
        for name, txt in list(files.items()) + [("batch.tmsh", "\n".join(lines) + "\n")]:
            d = txt.encode()
            ti = tarfile.TarInfo(name)
            ti.size, ti.mtime = len(d), 1700000000
            t.addfile(ti, io.BytesIO(d))
    subprocess.run([*lab.SSH, lab.BIGIP, "rm -rf /var/tmp/bnc_ras && mkdir -p /var/tmp/bnc_ras && tar -C /var/tmp/bnc_ras -xf -"],
                   input=buf.getvalue(), check=True)
    r = lab.bigip("cd /var/tmp/bnc_ras && tmsh -q < batch.tmsh 2>&1; rm -rf /var/tmp/bnc_ras", timeout=3600).stdout
    parts = re.split(r"^===J (\d+)$", r, flags=re.M)
    out = [None] * len(calls)
    for k in range(1, len(parts) - 1, 2):
        m = parts[k + 1]
        msgs = re.findall(r"bnc_ras:\d+: (error|warning): \[([^\]]*)\]", m)
        verdict = "error" if "Unexpected Error" in m else ("warning" if msgs else "ok")
        out[int(parts[k])] = {"verdict": verdict, "messages": [f"{a}: {b}" for a, b in msgs]}
    return out


def runtime(event: str, profiles: str, calls: list[str], traffic: str) -> list[dict]:
    body = [f"when {event} {{", "  set bq_o {}"]
    for i, c in enumerate(calls):
        body.append(f"  set bq_c {{{c}}}; set bq_rc [catch {{eval $bq_c}} bq_r]; regsub -all {{[\\r\\n]+}} $bq_r {{ / }} bq_r")
        body.append(f'  log local0. "BNCas|{i}|$bq_rc|[string range $bq_r 0 300]|end"')
    if event.startswith("HTTP_REQUEST"):
        body.append("  catch {HTTP::respond 200 content ok}")
    body.append("}")
    r = lab.run_case({"/Common/bnc_ras": "\n".join(body)}, [traffic], "BNCas", profiles=profiles, pool=False, wait=4)
    out = [None] * len(calls)
    for l in r["log"]:
        l = l[l.find("BNCas|"):]
        p = l.split("|")
        if len(p) >= 4 and p[-1] == "end":
            out[int(p[1])] = {"rc": int(p[2]), "result": "|".join(p[3:-1])}
    return out


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--grammar", required=True)
    ap.add_argument("--macros", required=True)
    ap.add_argument("--event", default="HTTP_REQUEST")
    ap.add_argument("--profiles", default="tcp {} http {}")
    ap.add_argument("--traffic", default="curl -sS -m5 -o /dev/null -H 'Host: bq.example' -H 'Cookie: bqc=c1' 'http://192.168.9.24:19912/a/b.html?x=1&y=2'")
    ap.add_argument("commands", nargs="+")
    a = ap.parse_args()
    grammar = json.load(open(a.grammar))["commands"]
    macros = {}
    for line in open(a.macros):
        f = line.rstrip("\n").split("\t")
        macros[f[0]] = {"base": f[1] if len(f) > 1 else "", "check": f[2] if len(f) > 2 else ""}
    plan = []
    for cmd in a.commands:
        for fi, form in enumerate(grammar[cmd]["forms"]):
            for c in cases(cmd, form["signature"], macros):
                plan.append({"command": cmd, "form": fi, **c, "call": " ".join([cmd] + [tcl_word(w) for w in c["args"]])})
    calls = [p["call"] for p in plan]
    ld = loader(a.event, calls)
    rt = runtime(a.event, a.profiles, calls, a.traffic)
    for p, l, r in zip(plan, ld, rt):
        p["loader"], p["runtime"] = l, r
    json.dump({"event": a.event, "profiles": a.profiles, "cases": plan}, sys.stdout, indent=1)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
