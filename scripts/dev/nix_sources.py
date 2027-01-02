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

"""Keep packaging/nix/sources.json in step with the rust/*.rev pins.

Nix names a download by the hash of its unpacked files, which a commit pin does
not give. --update downloads what changed and hashes it; it does not need Nix.
--check only compares the pins and uses no network.
"""

import argparse
import base64
import hashlib
import json
import re
import sys
import tarfile
import tempfile
import urllib.request
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
SOURCES = ROOT / "packaging/nix/sources.json"
SYNC_SCRIPT = ROOT / "scripts/dev/sync-bigip-control-rs.sh"


def nar_string(digest: Any, data: bytes) -> None:
    digest.update(len(data).to_bytes(8, "little"))
    digest.update(data)
    digest.update(bytes(-len(data) % 8))


def nar_node(digest: Any, path: Path) -> None:
    def put(*words: str | bytes) -> None:
        for word in words:
            nar_string(digest, word if isinstance(word, bytes) else word.encode())

    put("(", "type")
    if path.is_symlink():
        put("symlink", "target", str(path.readlink()))
    elif path.is_dir():
        put("directory")
        for child in sorted(path.iterdir(), key=lambda entry: entry.name.encode()):
            put("entry", "(", "name", child.name, "node")
            nar_node(digest, child)
            put(")")
    else:
        put("regular")
        if path.stat().st_mode & 0o100:
            put("executable", "")
        put("contents", path.read_bytes())
    put(")")


def nar_hash(path: Path) -> str:
    """Return the hash that Nix gives to a file tree."""
    digest = hashlib.sha256()
    nar_string(digest, b"nix-archive-1")
    nar_node(digest, path)
    return "sha256-" + base64.b64encode(digest.digest()).decode()


def download_hash(name: str, revision: str) -> str:
    url = f"https://github.com/bitwisecook/{name}/archive/{revision}.tar.gz"
    with tempfile.TemporaryDirectory() as scratch:
        with (
            urllib.request.urlopen(url) as response,
            tarfile.open(fileobj=response, mode="r|gz") as archive,
        ):
            archive.extractall(scratch, filter="tar")
        (top,) = Path(scratch).iterdir()
        return nar_hash(top)


def pins() -> dict[str, str]:
    names = re.findall(
        r"^fetch_pinned_dependency (\S+)$", SYNC_SCRIPT.read_text(), re.MULTILINE
    )
    return {
        name: (ROOT / f"rust/{name}.rev").read_text().strip() for name in sorted(names)
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--update", action="store_true")
    update = parser.parse_args().update

    recorded = json.loads(SOURCES.read_text()) if SOURCES.exists() else {}
    wanted = pins()
    stale = [
        name for name, rev in wanted.items() if recorded.get(name, {}).get("rev") != rev
    ]
    extra = sorted(recorded.keys() - wanted.keys())
    if not stale and not extra:
        print(f"ok: {SOURCES.relative_to(ROOT)} matches {len(wanted)} pins")
        return 0
    if not update:
        print(
            f"stale: {', '.join(stale + extra)}; run 'make update-nix-sources'",
            file=sys.stderr,
        )
        return 1

    for name in stale:
        recorded[name] = {
            "rev": wanted[name],
            "hash": download_hash(name, wanted[name]),
        }
        print(f"updated {name}")
    SOURCES.write_text(
        json.dumps({name: recorded[name] for name in wanted}, indent=2) + "\n"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
