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

use super::*;
use tcl_lexer::Span;

/// Dialect-invariant optimiser contract (Tcl 8.4–9.1, no interpreter): message
/// wording never selects between competing replacements (#2426).
#[test]
fn rewording_a_candidate_does_not_change_the_surviving_replacement() {
    let winner = |first: &str, second: &str| {
        let mut opts = vec![
            Optimisation::new(DiagCode::O100, first, Span::new(6, 7), "z"),
            Optimisation::new(DiagCode::O100, second, Span::new(6, 7), "y"),
        ];
        sort_optimisations(&mut opts);
        let selected = select_non_overlapping(&opts);
        assert_eq!(selected.len(), 1);
        selected[0].replacement.clone()
    };
    assert_eq!(winner("a", "b"), "y");
    assert_eq!(winner("b", "a"), "y");
}

#[test]
fn multipass_reports_only_edits_that_change_source() {
    let source = "set x 5";
    let mut hint = Optimisation::new(DiagCode::O102, "hint", Span::new(0, 7), "set x 6");
    hint.hint_only = true;
    let unchanged = Optimisation::new(DiagCode::O100, "unchanged", Span::new(0, 7), source);
    let invalid = Optimisation::new(DiagCode::O100, "invalid", Span::new(0, 99), "");
    let changed = Optimisation::new(DiagCode::O100, "changed", Span::new(6, 7), "6");
    let candidates = vec![hint, unchanged, invalid, changed.clone(), changed];
    let (text, applied, iterations) = optimise_source_multipass_using(
        source,
        1,
        |_| candidates.clone(),
        |_, candidates| candidates,
    );
    assert_eq!(text, "set x 6");
    assert_eq!(iterations, 1);
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].message, "changed");
    let (text, applied, _) = optimise_source_multipass_using(
        source,
        1,
        |_| candidates[..3].to_vec(),
        |_, candidates| candidates,
    );
    assert_eq!(text, source);
    assert_eq!(applied.len(), 0);
}
