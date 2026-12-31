#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Compare a tcl-lsp build with tclsh on the TclOO programs. See README.md."""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
sys.path.insert(0, str(REPO / ".claude/skills/tcl-probe"))
import tcl_probe

TRANSFORMS = {
    "opt": ["opt"],
    "minify": ["minify"],
    "compact": ["minify", "--compact"],
    "aggressive": ["minify", "--aggressive"],
    "format": ["format"],
}
# Hints about style, not about whether the program works.
IGNORED = re.compile(r"O\d+|W111|W302")
RENAMEABLE = {"class", "method", "variable", "property", "function"}
WORDS = re.compile(
    r"(?:(?:method|property|classmethod|forward|filter|export|create|superclass"
    r"|mixin|classvariable|link|variable)\s+(?:-\w+ )*|\{link |my |myclass )\{?(\w+)"
)
FRESH = "zzfresh"


def tclsh(text, version):
    with tempfile.TemporaryDirectory() as directory:
        script = Path(directory) / "m.tcl"
        script.write_text(text)
        try:
            run = subprocess.run(
                [f"tclsh{version}", str(script)],
                capture_output=True,
                text=True,
                timeout=10,
                cwd=directory,
                check=False,
            )
        except subprocess.TimeoutExpired:
            return ["timeout", "", ""]
    clean = lambda s: re.sub(r"::oo::Obj\d+", "OBJ", s)
    return [run.returncode, clean(run.stdout), clean(run.stderr.split("\n")[0])]


def reports(tcl, version, path):
    run = subprocess.run(
        [tcl, "diag", "--json", "--dialect", f"tcl{version}", str(path)],
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )
    found = set()

    def walk(node):
        if isinstance(node, dict):
            if (
                "code" in node
                and "message" in node
                and not IGNORED.fullmatch(node["code"])
            ):
                found.add(f"{node['code']} {node['message']}")
            for child in node.values():
                walk(child)
        elif isinstance(node, list):
            for child in node:
                walk(child)

    walk(json.loads(run.stdout))
    return sorted(found)


def changed_by(tcl, version, text, before):
    changed = []
    for name, arguments in TRANSFORMS.items():
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "x.tcl"
            source.write_text(text)
            run = subprocess.run(
                [tcl, *arguments, "--dialect", f"tcl{version}", str(source)],
                capture_output=True,
                text=True,
                timeout=120,
                check=False,
            )
            after = run.stdout or source.read_text()
        if (run.returncode and not run.stdout) or tclsh(after, version) != before:
            changed.append(name)
    return changed


def rename_sites(session, uri, text):
    reply = session.request(
        "textDocument/semanticTokens/full", {"textDocument": {"uri": uri}}
    )
    legend = session.init_result["capabilities"]["semanticTokensProvider"]["legend"]
    lines, line, column, sites = text.split("\n"), 0, 0, set()
    data = reply["data"]
    for i in range(0, len(data), 5):
        down, across, length, kind, _ = data[i : i + 5]
        line, column = line + down, across if down else column + across
        if legend["tokenTypes"][kind] in RENAMEABLE:
            sites.add((line, column, lines[line][column : column + length]))
    for match in WORDS.finditer(text):
        start = match.start(1)
        sites.add(
            (
                text.count("\n", 0, start),
                start - text.rfind("\n", 0, start) - 1,
                match[1],
            )
        )
    return sorted(sites)


def with_name(name, run):
    return [str(part).replace(FRESH, name) for part in run]


def broken_renames(server, version, text, before):
    broken, seen = [], set()
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "m.tcl"
        path.write_text(text)
        with tcl_probe.LspSession(Path(directory), Path(server), 60) as session:
            uri = session.open(path, f"tcl{version}")
            for line, column, word in rename_sites(session, uri, text):
                old = re.sub(r"^\$\{?|\}$", "", word)
                if not re.fullmatch(r"[A-Za-z]\w*", old):
                    continue
                at = column + len(word) - len(word.lstrip("${"))
                reply = tcl_probe.op_rename(
                    session, uri, {"line0": line, "col0": at}, FRESH
                )
                if reply.get("error") or not reply["locations"]:
                    continue
                edits = sorted(
                    (e["line0"], e["col0"], e["end_col0"], e["new_text"])
                    for e in reply["locations"]
                )
                if tuple(edits) in seen:
                    continue
                seen.add(tuple(edits))
                lines = text.split("\n")
                for row, start, end, new in reversed(edits):
                    lines[row] = lines[row][:start] + new + lines[row][end:]
                after = tclsh("\n".join(lines), version)
                if with_name(old, after) != with_name(old, before):
                    broken.append(f"{old} at {line + 1}:{column + 1}")
    return broken


def check(job):
    options, path, version = job
    text = path.read_text()
    before = tclsh(text, version)
    result = {"tclsh": before, "reports": reports(options.tcl, version, path)}
    if path.parent.name.startswith("valid"):
        result["changed_by"] = changed_by(options.tcl, version, text, before)
        if options.server:
            result["broken_renames"] = broken_renames(
                options.server, version, text, before
            )
    return f"{path.parent.name}/{path.name} {version}", result


def compare(name, old, new):
    better, worse = [], []
    if old["tclsh"] != new["tclsh"]:
        worse.append("tclsh itself answers differently, check its version")
    faulty = name.startswith("faulty")
    for key in ("reports", "changed_by", "broken_renames"):
        if key not in new:
            continue
        gone = sorted(set(old.get(key, [])) - set(new[key]))
        come = sorted(set(new[key]) - set(old.get(key, [])))
        if faulty:
            gone, come = come, gone
        better += [f"{key}: {item}" for item in gone]
        worse += [f"{key}: {item}" for item in come]
    return better, worse


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tcl", required=True, help="the tcl command to test")
    parser.add_argument(
        "--server", help="tcl-lsp-server; without it renames are skipped"
    )
    parser.add_argument(
        "--only", default="", help="check only programs whose path has this text"
    )
    parser.add_argument("--jobs", type=int, default=os.cpu_count())
    parser.add_argument("--baseline", type=Path, default=HERE / "baseline.json")
    parser.add_argument(
        "--write", action="store_true", help="record the results as the baseline"
    )
    options = parser.parse_args()
    options.tcl = str(Path(options.tcl).resolve())
    if options.server:
        options.server = str(Path(options.server).resolve())

    jobs = []
    for path in sorted((HERE / "programs").glob("*/*.tcl")):
        versions = ["9.0"] if path.parent.name.endswith("9.0") else ["8.6", "9.0"]
        if options.only in str(path.relative_to(HERE)):
            jobs += [(options, path, version) for version in versions]
    results = {}
    with ThreadPoolExecutor(options.jobs) as pool:
        for done, (name, result) in enumerate(pool.map(check, jobs), 1):
            results[name] = result
            print(f"\r{done}/{len(jobs)}", end="", file=sys.stderr, flush=True)
    print(file=sys.stderr)

    if options.write:
        options.baseline.write_text(
            json.dumps(results, indent=1, sort_keys=True) + "\n"
        )
        print(f"wrote {len(results)} results")
        return 0
    baseline = json.loads(options.baseline.read_text())
    regressions = 0
    for name, new in results.items():
        if name not in baseline:
            print(f"NEW     {name}")
            continue
        better, worse = compare(name, baseline[name], new)
        for line in better:
            print(f"BETTER  {name}: {line}")
        for line in worse:
            print(f"WORSE   {name}: {line}")
        regressions += len(worse)
    print(f"{len(results)} results, {regressions} worse than the baseline")
    return 1 if regressions else 0


if __name__ == "__main__":
    sys.exit(main())
