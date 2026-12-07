#!/usr/bin/env python3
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

"""Stage the same 106a analyser example on either side of the crate split."""

from __future__ import annotations

import argparse
import hashlib
import re
import subprocess
from pathlib import Path
from urllib.request import urlopen

FIXTURE_REV = "fe18ee3dcc0ab7e034596ec0d79e3db3cb34978d"
FIXTURE_URL = f"https://raw.githubusercontent.com/Dechcaudron/overrides/{FIXTURE_REV}/src/overrides"
FIXTURE_SHA256 = "b004d3ab61e2bdb4b57b005d5b373548da5d9b91c795253981b5d4437d37146f"
PROBE = Path(__file__).with_name("analyser_repeat_probe.rs")


def fixture_bytes(path: Path) -> bytes:
    if path.exists():
        source = path.read_bytes()
    else:
        with urlopen(f"{FIXTURE_URL}/cmdOverrides.tcl", timeout=30) as response:
            first = response.read(128 * 1024).splitlines(keepends=True)
        with urlopen(f"{FIXTURE_URL}/overrides.tcl", timeout=30) as response:
            second = response.read(128 * 1024).splitlines(keepends=True)
        if first and first[-1] == b"\n":
            first.pop()
        source = b"".join(
            first
            + [
                row
                for row in second
                if not row.startswith((b"source ", b"package provide "))
            ]
            + [b"set probe 1\n"]
        )
    if (
        source.count(b"\n") != 687
        or hashlib.sha256(source).hexdigest() != FIXTURE_SHA256
    ):
        raise ValueError("Overrides splice does not match the pinned 687-line fixture")
    return source


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkout", type=Path, required=True)
    parser.add_argument("--revision", required=True, help="Full checkout commit SHA")
    parser.add_argument("--fixture", type=Path, required=True)
    args = parser.parse_args()
    try:
        if not re.fullmatch(r"[a-fA-F0-9]{40}", args.revision):
            raise ValueError("expected a full commit SHA")
        revision = subprocess.check_output(
            ["git", "-C", str(args.checkout), "rev-parse", "HEAD"],
            text=True,
            timeout=10,
        ).strip()
        if revision != args.revision.lower():
            raise ValueError("checkout HEAD differs from the requested revision")
        if subprocess.check_output(
            ["git", "-C", str(args.checkout), "status", "--porcelain"],
            timeout=10,
        ):
            raise ValueError("probe requires a clean disposable checkout")

        source = PROBE.read_text()
        rust = args.checkout / "rust"
        if (rust / "tcl-diagnostics" / "Cargo.toml").is_file():
            package = "tcl-db-it"
        elif (rust / "tcl-compiler" / "Cargo.toml").is_file():
            package = "tcl-lsp-db-it"
            source = source.replace(
                "use tcl_diagnostics::analyser::Analyser;",
                "use tcl_compiler::analyser::Analyser;",
            ).replace(
                "tcl_catalogue::install_with!(&tcl_spectcl::core_surfaces::JIM)",
                "tcl_spectcl::core_surfaces::install()",
            )
        else:
            raise ValueError("no supported analyser owner in the checkout")
        examples = rust / package / "examples"
        if not (examples.parent / "Cargo.toml").is_file():
            raise ValueError(f"{package} is missing from the checkout")

        fixture = fixture_bytes(args.fixture)
        if not args.fixture.exists():
            args.fixture.parent.mkdir(parents=True, exist_ok=True)
            with args.fixture.open("xb") as file:
                file.write(fixture)
        examples.mkdir(exist_ok=True)
        with (examples / "analyser_repeat_probe.rs").open("x") as file:
            file.write(source)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.error(str(error))
    print(package)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
