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

"""Hold xtask gate reachability to make's parsed prerequisites."""

import os
import re
import subprocess
import sys
from pathlib import Path


def main():
    root = Path(__file__).resolve().parents[2]
    makefile = Path(sys.argv[1]) if len(sys.argv) > 1 else root / "Makefile"
    result = subprocess.run(
        [
            os.environ.get("TCL_GATE_MAKE", "make"),
            "-pRrq",
            "-f",
            str(makefile),
            "--eval=__xtask_gate_inventory:",
            "__xtask_gate_inventory",
        ],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode:
        sys.exit("FAIL: could not read make prerequisites: " + result.stderr.strip())
    targets = {}
    for line in result.stdout.splitlines():
        match = re.match(r"^([a-zA-Z0-9_-]+):(?:\s+(.*))?$", line)
        if match:
            targets.setdefault(match[1], set()).update((match[2] or "").split())
    if "xtask-check" not in targets:
        sys.exit("FAIL: make did not expose xtask-check prerequisites")
    outside = {
        "xtask-check",
        # These refresh external evidence rather than check authored inputs.
        "xtask-audit-option-dialects",
        # The oracle requires a local BIG-IP extract.
        "xtask-registry-oracle",
    }
    reachable = set()
    pending = ["xtask-check"]
    while pending:
        target = pending.pop()
        if target not in reachable:
            reachable.add(target)
            pending.extend(targets.get(target, ()))
    missing = sorted(
        name
        for name in targets
        if name.startswith("xtask-") and name not in outside | reachable
    )
    if missing:
        sys.exit(
            "FAIL: xtask gates unreachable from xtask-check: " + ", ".join(missing)
        )
    print("ok: every xtask gate is reachable from xtask-check")


if __name__ == "__main__":
    main()
