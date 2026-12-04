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

//! Questions other passes ask of a built function unit's value facts: the
//! exact value a word has at a statement, and the original diagnostic values
//! of a logical source function.

use std::collections::{HashMap, HashSet};

use tcl_analysis::value_transfer::FoldedType;
use tcl_lowering::ssa::ValueKey;
use tcl_values::lattice::LatticeValue;

mod original_diagnostic_values;
mod proven_values;

pub use original_diagnostic_values::OriginalDiagnosticValues;
pub use proven_values::{
    StatementId, SubstitutionHost, proven_return_word_value, proven_substituted_word_value,
    proven_word_value, return_command_tokens, substitution_calls,
};
pub(crate) use proven_values::{
    proven_return_word_value_with_facts, proven_substituted_word_value_with_facts,
    proven_word_value_with_facts,
};

/// The same positioned word evaluation reads either executable facts or the
/// separately authenticated diagnostic contents. Only executable facts carry
/// a representation projection.
#[derive(Clone, Copy)]
pub(crate) struct ProvenReadFacts<'a> {
    values: &'a HashMap<ValueKey, LatticeValue>,
    folded_types: Option<&'a HashMap<ValueKey, FoldedType>>,
    reached: &'a HashSet<tcl_binding::command_binding::cfg::BlockId>,
    /// The registry whose const-folds prove a whole-word command
    /// substitution; `None` proves none.
    folds: Option<tcl_registry::facts::FactView<'a>>,
}
