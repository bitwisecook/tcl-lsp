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

use tcl_registry::traits::{clause_keywords_without_command_spec, clause_noise_keywords};

/// The derivation replaced two hand-kept tables; it must answer exactly
/// what they said, which is also what the generated `TextMate` keyword
/// lists were built from.
#[test]
fn derived_clause_keyword_tables_equal_the_pinned_lists() {
    super::install_surfaces();
    assert_eq!(
        clause_keywords_without_command_spec(),
        ["else", "elseif", "finally", "on", "trap"]
    );
    assert_eq!(clause_noise_keywords(), ["then"]);
}
