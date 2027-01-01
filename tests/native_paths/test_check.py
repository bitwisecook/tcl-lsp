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

from check import HERE, compare, known, parse


def test_parse_keeps_tabs_and_skips_other_lines():
    assert parse("a\tb\tc\nnoise\nempty\t\n") == {"a": "b\tc", "empty": ""}


def test_compare_counts_only_what_has_no_reason():
    lines, unexplained = compare(
        {"a": "1", "b": "2", "c": "3"}, {"a": "1", "b": "x", "d": "4"}, {"b": "a limit"}
    )
    assert unexplained == 2
    assert [line.split()[0] for line in lines if not line.startswith(" ")] == [
        "same",
        "known",
        "DIFFERENT",
        "DIFFERENT",
    ]


def test_every_known_difference_names_a_case():
    for system in ("windows", "macos"):
        script = (HERE / f"{system}.tcl").read_text("utf-8")
        for name in known(system):
            assert name in script
