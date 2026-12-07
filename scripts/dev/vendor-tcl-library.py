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

"""Vendor each pinned Tcl release's script library into tcl-platform.

Copies `tmp/tcl<patchlevel>/library` (fetched by the fetch-tcl-source skill)
into `rust/tcl-platform/vendor/tcl_library/tcl<patchlevel>/`, unmodified, and
writes its `manifest.json`. `cargo xtask runtime-stdlib` checks the result.

The data trees `encoding/`, `tzdata/` and `msgs/` are left out: the VM's
encodings and `clock` are native and read none of them.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sys
from pathlib import Path

SOURCE_URL = "https://github.com/tcltk/tcl/tree/{tag}"

# Upstream commit of each release tag (`git ls-remote https://github.com/tcltk/tcl`).
RELEASES = {
    "8.4.20": "9ccfe9d1b35741ff7323837f6485ffe48b06fad9",
    "8.5.19": "160d612a6b2b1c2c0db27236d648b7bc1364570c",
    "8.6.18": "515167c897a7c8066abfbd71e8fe7bd8bf3569de",
    "9.0.4": "c655b4770b1d6d32a8cbffd6cef59db6029fe19e",
    "9.1.0": "0c6bad08d91fa2ad51f05a50a41f8c1ea82ce985",
}

EXCLUDED_DIRS = {"encoding", "tzdata", "msgs"}
VENDOR = Path("rust/tcl-platform/vendor/tcl_library")


def library_files(library: Path) -> list[str]:
    return sorted(
        path.relative_to(library).as_posix()
        for path in library.rglob("*")
        if path.is_file() and path.relative_to(library).parts[0] not in EXCLUDED_DIRS
    )


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def revision(patchlevel: str, commit: str, files: list[dict]) -> str:
    """Patchlevel, twelve characters of the commit and of the digest over the
    embedded files' paths and hashes: the form `cargo xtask runtime-stdlib`
    computes."""
    digest = hashlib.sha256()
    for entry in sorted((f for f in files if f["embedded"]), key=lambda f: f["path"]):
        digest.update(f"{entry['path']}\t{entry['sha256']}\n".encode())
    return f"{patchlevel}+{commit[:12]}.{digest.hexdigest()[:12]}"


def manifest(patchlevel: str, commit: str, tree: Path) -> dict:
    library = tree / "library"
    files = [
        {
            "path": rel,
            "source": f"library/{rel}",
            "sha256": sha256((library / rel).read_bytes()),
            "embedded": True,
        }
        for rel in library_files(library)
    ]
    files.append(
        {
            "path": "license.terms",
            "source": "license.terms",
            "sha256": sha256((tree / "license.terms").read_bytes()),
            "embedded": False,
        }
    )
    files.sort(key=lambda f: f["path"])
    return {
        "schema_version": 1,
        "tcl_patchlevel": patchlevel,
        "source_url": SOURCE_URL.format(tag="core-" + patchlevel.replace(".", "-")),
        "source_revision": commit,
        "revision": revision(patchlevel, commit, files),
        "files": files,
    }


def vendor(root: Path, patchlevel: str, commit: str) -> str:
    tree = root / "tmp" / f"tcl{patchlevel}"
    if not (tree / "library" / "init.tcl").is_file():
        raise SystemExit(
            f"{tree}: no Tcl {patchlevel} source tree (run fetch-tcl-source)"
        )
    target = root / VENDOR / f"tcl{patchlevel}"
    shutil.rmtree(target, ignore_errors=True)
    data = manifest(patchlevel, commit, tree)
    for entry in data["files"]:
        destination = target / entry["path"]
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(tree / entry["source"], destination)
    (target / "manifest.json").write_text(json.dumps(data, indent=2) + "\n")
    return data["revision"]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--root", type=Path, default=Path(__file__).resolve().parents[2]
    )
    parser.add_argument("releases", nargs="*", default=list(RELEASES))
    args = parser.parse_args(argv)
    for patchlevel in args.releases:
        if patchlevel not in RELEASES:
            print(f"unknown release {patchlevel}", file=sys.stderr)
            return 2
        print(f"{patchlevel}: {vendor(args.root, patchlevel, RELEASES[patchlevel])}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
