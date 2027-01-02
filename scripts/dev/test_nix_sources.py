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

import tempfile
import unittest
from pathlib import Path

import nix_sources


class NarHash(unittest.TestCase):
    def test_matches_nix(self) -> None:
        """The expected value is what 'nix hash path' printed for this tree."""
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            (root / "a.txt").write_text("hi")
            (root / "b").mkdir()
            (root / "b/run").write_text("#!/bin/sh\n")
            (root / "b/run").chmod(0o755)
            (root / "link").symlink_to("a.txt")
            self.assertEqual(
                nix_sources.nar_hash(root),
                "sha256-FinqU1aVF5J+jnlqXvqomkbRsRWj6qA0Bb7elX2BpwU=",
            )


if __name__ == "__main__":
    unittest.main()
