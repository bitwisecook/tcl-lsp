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

//! The per-procedure optimisation memo and the callee projection it reads.

use super::*;
use crate::optimisation_solve::{opt_callee_from_summary, opt_callee_to_summary};

#[test]
fn the_opt_projection_keeps_completion_and_defaults() {
    let mut summary = ProcSummary::unknown("::bumpd");
    summary.params = vec!["name".to_owned()];
    summary
        .param_defaults
        .insert("name".to_owned(), "n".to_owned());
    summary.completes = true;
    let projected = opt_callee_to_summary(&opt_callee_from_summary(&summary));
    assert_eq!(projected.param_defaults, summary.param_defaults);
    assert!(projected.completes);
}
