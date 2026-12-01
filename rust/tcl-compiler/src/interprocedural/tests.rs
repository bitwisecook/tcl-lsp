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

mod call_targets;
mod method_summaries;
mod parameter_observations;
mod return_summaries;

use super::*;

#[test]
fn arity_from_names_handles_trailing_args() {
    assert_eq!(
        arity_from_names(&["a".to_owned(), "args".to_owned()]),
        Arity::at_least(1)
    );
    assert_eq!(
        arity_from_names(&["a".to_owned(), "b".to_owned()]),
        Arity::exact(2)
    );
    assert_eq!(arity_from_names(&[]), Arity::exact(0));
}

#[test]
fn proc_summary_unknown_is_conservative() {
    let s = ProcSummary::unknown("::mystery");
    assert!(s.has_unknown_calls);
    assert!(s.writes_global);
    assert!(!s.pure);
    assert_eq!(s.effect_reads, EffectRegion::UNKNOWN_STATE);
    assert_eq!(s.effect_writes, EffectRegion::UNKNOWN_STATE);
}

// summary-building tests
