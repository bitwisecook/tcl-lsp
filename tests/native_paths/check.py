# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Compare a `tclvm` on Windows or macOS with the saved answers of C Tcl 9.1.

    check.py TCLVM [--tcl-library DIR] [--tclsh TCLSH [--save]]

Each case prints `same`, `known` or `DIFFERENT` with both answers. The exit
status is 1 if a case is different that `known.tsv` doesn't explain. With
`--tclsh`, a real `tclsh` 9.1 answers instead of the saved file, and `--save`
writes its answers to that file.
"""

from __future__ import annotations

import argparse
import io
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SYSTEMS = {"win32": "windows", "darwin": "macos"}


def parse(text: str) -> dict[str, str]:
    """Answers by case name, from lines of `name TAB answer`."""
    rows = (line.split("\t", 1) for line in text.splitlines())
    return {row[0]: row[1] for row in rows if len(row) == 2}


def known(system: str) -> dict[str, str]:
    """The reasons for the differences that are left, by case name."""
    rows = (
        line.split("\t")
        for line in (HERE / "known.tsv").read_text("utf-8").splitlines()
    )
    return {row[1]: row[2] for row in rows if len(row) == 3 and row[0] == system}


def run(command: list[str], script: Path, library: Path | None) -> str:
    """What `script` prints, run in an empty directory."""
    env = {
        k: v
        for k, v in os.environ.items()
        if k not in {"TCL_LIBRARY", "TCL_UNDER_TEST"}
    }
    # A Tcl list of the words, each in braces.
    env["TCL_UNDER_TEST"] = " ".join(
        "{" + word.replace("\\", "/") + "}" for word in command
    )
    if library:
        env["TCL_LIBRARY"] = library.resolve().as_posix()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as work:
        done = subprocess.run(
            [*command, str(script)],
            cwd=os.path.realpath(work),
            env=env,
            capture_output=True,
            timeout=600,
            check=False,
        )
    sys.stderr.write(done.stderr.decode("utf-8", "replace"))
    if done.returncode:
        raise SystemExit(f"{command[0]} ended with status {done.returncode}")
    return done.stdout.decode("utf-8", "replace")


def compare(
    answers: dict[str, str], results: dict[str, str], reasons: dict[str, str]
) -> tuple[list[str], int]:
    """The report's lines, and how many differences have no reason."""
    lines, unexplained = [], 0
    for name in dict.fromkeys([*answers, *results]):
        want, got = answers.get(name), results.get(name)
        if want == got:
            lines.append(f"same       {name}: {got}")
            continue
        reason = reasons.get(name)
        unexplained += reason is None
        lines.append(f"{'known     ' if reason else 'DIFFERENT '} {name}")
        lines.append(
            f"             C Tcl: {'(no such case)' if want is None else want}"
        )
        lines.append(f"             tclvm: {'(not answered)' if got is None else got}")
        if reason:
            lines.append(f"             {reason}")
    return lines, unexplained


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("tclvm", type=Path)
    parser.add_argument(
        "--tcl-library", type=Path, help="the library of Tcl 9.1, for auto_execok"
    )
    parser.add_argument(
        "--tclsh", type=Path, help="a tclsh 9.1 to take the answers from"
    )
    parser.add_argument(
        "--save", action="store_true", help="save the answers of --tclsh"
    )
    options = parser.parse_args()
    system = SYSTEMS.get(sys.platform)
    if system is None:
        parser.error("this runs on Windows and macOS only")
    if options.save and not options.tclsh:
        parser.error("--save needs --tclsh")

    script, saved = HERE / f"{system}.tcl", HERE / f"{system}.tsv"
    if options.tclsh:
        text = run([str(options.tclsh.resolve())], script, options.tcl_library)
        if options.save:
            saved.write_text(text, "utf-8", newline="\n")
    elif saved.exists():
        text = saved.read_text("utf-8")
    else:
        parser.error(
            f"{saved.name} isn't there yet: take the answers with --tclsh PATH --save"
        )
    answers = parse(text)
    if options.tcl_library is None:
        answers = {
            name: answer
            for name, answer in answers.items()
            if not name.startswith(("execok-", "registry-package"))
        }
    tclvm = [str(options.tclvm.resolve()), "--tcl-version", "9.1"]
    results = parse(run(tclvm, script, options.tcl_library))
    lines, unexplained = compare(answers, results, known(system))
    if isinstance(sys.stdout, io.TextIOWrapper):
        sys.stdout.reconfigure(encoding="utf-8")
    print("\n".join(lines))
    same = sum(line.startswith("same") for line in lines)
    print(
        f"\n{len(answers)} cases, {same} the same, {unexplained} different without a known reason"
    )
    return 1 if unexplained else 0


if __name__ == "__main__":
    sys.exit(main())
