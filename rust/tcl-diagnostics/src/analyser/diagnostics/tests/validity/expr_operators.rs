// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! W003: `expr` operators the active dialect does not have, their tight spans and portable rewrites.

use super::*;

#[test]
fn contains_gated_word_handles_boundaries() {
    // No false positives on identifiers that contain the keyword.
    assert!(!contains_gated_word("$alt"));
    assert!(!contains_gated_word("$align"));
    assert!(!contains_gated_word("inner"));
    assert!(!contains_gated_word("$gem"));
    // Real matches at word boundaries.
    assert!(contains_gated_word("$x lt $y"));
    assert!(contains_gated_word("$x\tlt\t$y"));
    assert!(contains_gated_word("($x)lt($y)"));
    assert!(contains_gated_word("lt $y"));
    assert!(contains_gated_word("$x lt"));
}
