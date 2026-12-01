#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Capture the reference answers for one script-oracle group.

    capture.py GROUP_DIR [--shell NAME=PATH ...]

GROUP_DIR holds `cases.tcl` (cases headed `## name`) and `shells` (one
capture name per line, such as `tclsh-8.6.18` or `jimsh-0.84`). Each case is
run in a fresh process of each shell, wrapped in the driver that
`it_5/script_oracle.rs` also runs in the VM, and the driver's final line is
written to `GROUP_DIR/<capture name>.json` (as `hex:` and its bytes when the
line is not UTF-8, which only jimsh writes).

Default shell paths: `tclsh-X.Y.Z` is `tclshX.Y` on PATH; `jimsh-*` is
`tmp/jimtcl-oracle/jimsh` under the repository root.
"""
import json, os, subprocess, sys, tempfile

SENTINEL = "\x01ORACLE\x01"
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", "..", "..", ".."))


def cases(path):
    out, name, body = [], None, []
    for line in open(path, encoding="utf-8"):
        if line.startswith("## "):
            if name:
                out.append((name, "".join(body)))
            name, body = line[3:].split()[0], []
        elif name:
            body.append(line)
    if name:
        out.append((name, "".join(body)))
    names = [n for n, _ in out]
    dup = {n for n in names if names.count(n) > 1}
    if dup:
        sys.exit(f"duplicate case names: {sorted(dup)}")
    return out


def driver(body):
    # Keep in step with `DRIVER` in it_5/script_oracle.rs.
    return (
        "set __code [catch {\n" + body + "} __result]\n"
        "if {$__code == 1 && [info exists ::errorCode]} {set __ec $::errorCode} else {set __ec {}}\n"
        "set __line [list $__code $__result $__ec]\n"
    )


def shell_path(name, overrides):
    if name in overrides:
        return overrides[name]
    if name.startswith("tclsh-"):
        major_minor = ".".join(name[len("tclsh-"):].split(".")[:2])
        return "tclsh" + major_minor
    if name.startswith("jimsh-"):
        return os.path.join(ROOT, "tmp", "jimtcl-oracle", "jimsh")
    sys.exit(f"unknown shell {name}")


def run(shell, body):
    text = (
        driver(body)
        + "catch {fconfigure stdout -translation lf -encoding utf-8}\n"
        + f'puts -nonewline "{SENTINEL}$__line"\n'
    )
    with tempfile.NamedTemporaryFile("w", suffix=".tcl", delete=False, encoding="utf-8") as f:
        f.write(text)
    try:
        p = subprocess.run([shell, f.name], capture_output=True, timeout=60)
    finally:
        os.unlink(f.name)
    out = p.stdout
    marker = SENTINEL.encode()
    if marker not in out:
        return "<no line: exit %d: %s>" % (p.returncode, p.stderr.decode("utf-8", "replace").strip())
    line = out.rsplit(marker, 1)[1]
    try:
        return line.decode("utf-8")
    except UnicodeDecodeError:
        # Jim writes its bytes as they are; keep a line that is not UTF-8 as hex.
        return "hex:" + line.hex()


def main():
    group = sys.argv[1]
    overrides = dict(a.split("=", 1) for a in sys.argv[2:] if "=" in a)
    all_cases = cases(os.path.join(group, "cases.tcl"))
    for shell in open(os.path.join(group, "shells")).read().split():
        path = shell_path(shell, overrides)
        answers = {name: run(path, body) for name, body in all_cases}
        with open(os.path.join(group, shell + ".json"), "w", encoding="utf-8") as f:
            json.dump(answers, f, indent=1, ensure_ascii=False, sort_keys=True)
            f.write("\n")
        print(shell, len(answers))


if __name__ == "__main__":
    main()
