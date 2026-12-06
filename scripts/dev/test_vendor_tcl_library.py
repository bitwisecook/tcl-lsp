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

"""Controls for vendor-tcl-library.py."""

import hashlib
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

_SPEC = importlib.util.spec_from_file_location(
    "vendor_tcl_library", Path(__file__).with_name("vendor-tcl-library.py")
)
vendor = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(vendor)

ROOT = Path(__file__).resolve().parents[2]


def fake_tree(root: Path, patchlevel: str) -> None:
    tree = root / "tmp" / f"tcl{patchlevel}"
    files = {
        "library/init.tcl": f"package require -exact tcl {patchlevel}\n",
        "library/tclIndex": "# index\n",
        "library/tcltest/pkgIndex.tcl": "# tcltest\n",
        "library/encoding/ascii.enc": "S\n",
        "library/tzdata/UTC": "# zone\n",
        "library/msgs/fr.msg": "# fr\n",
        "license.terms": "licence\n",
    }
    for path, text in files.items():
        (tree / path).parent.mkdir(parents=True, exist_ok=True)
        (tree / path).write_text(text)


class VendorTests(unittest.TestCase):
    def test_vendors_the_library_less_its_data_trees(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            fake_tree(root, "9.1.0")
            revision = vendor.vendor(root, "9.1.0", "0" * 40)
            target = root / vendor.VENDOR / "tcl9.1.0"
            manifest = json.loads((target / "manifest.json").read_text())
            paths = [entry["path"] for entry in manifest["files"]]
            self.assertEqual(
                paths,
                ["init.tcl", "license.terms", "tclIndex", "tcltest/pkgIndex.tcl"],
            )
            self.assertEqual(manifest["revision"], revision)
            self.assertTrue(revision.startswith("9.1.0+000000000000."))
            licence = next(e for e in manifest["files"] if e["path"] == "license.terms")
            self.assertFalse(licence["embedded"])
            self.assertEqual(
                licence["sha256"], hashlib.sha256(b"licence\n").hexdigest()
            )
            self.assertFalse((target / "encoding").exists())

    def test_the_revision_moves_with_an_embedded_file_only(self):
        files = [
            {"path": "a.tcl", "sha256": "aa", "embedded": True},
            {"path": "license.terms", "sha256": "ll", "embedded": False},
        ]
        base = vendor.revision("9.0.4", "1" * 40, files)
        changed_licence = [files[0], {**files[1], "sha256": "xx"}]
        changed_file = [{**files[0], "sha256": "ab"}, files[1]]
        self.assertEqual(base, vendor.revision("9.0.4", "1" * 40, changed_licence))
        self.assertNotEqual(base, vendor.revision("9.0.4", "1" * 40, changed_file))

    def test_every_vendored_manifest_states_its_own_revision(self):
        for patchlevel, commit in vendor.RELEASES.items():
            path = ROOT / vendor.VENDOR / f"tcl{patchlevel}" / "manifest.json"
            manifest = json.loads(path.read_text())
            self.assertEqual(manifest["source_revision"], commit)
            self.assertEqual(
                manifest["revision"],
                vendor.revision(patchlevel, commit, manifest["files"]),
            )


if __name__ == "__main__":
    unittest.main()
