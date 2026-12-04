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

//! Questions other passes ask of the transfer: proven word values over solved facts, and structure-only questions over source words.

use std::collections::HashSet;
use tcl_lexer::LexerConfig;
use tcl_lowering::ssa::{SsaStatement, Symbol};

mod dict_bodies;
mod resolved_calls;
mod templates_and_selections;

pub use dict_bodies::{
    DictBinder, dict_body_operand_with_metadata_context, dict_body_with_metadata_context,
};
pub(crate) use resolved_calls::cell_update_range_model;
pub use resolved_calls::{
    resolved_body_absorbs_completion, resolved_cell_update, resolved_iteration_plan,
    resolved_literal_semantics, selected_iteration_plan, typed_incr_creates_absent,
};
pub(crate) use templates_and_selections::statement_selection;
pub use templates_and_selections::{WordForm, literal_selection};

/// The names the statement `at` writes, when one of the command
/// substitutions `calls` its words perform has run before the read at
/// `start` (or the read's position is unknown); otherwise none.
#[must_use]
pub fn written_before(
    at: &SsaStatement,
    start: Option<u32>,
    calls: &[tcl_binding::word_subst::LiftedCall],
) -> HashSet<Symbol> {
    let ran = start.is_none_or(|start| calls.iter().any(|call| call.span.end() <= start));
    if ran {
        at.defs.keys().copied().collect()
    } else {
        HashSet::new()
    }
}

/// The variable a branch condition's `Raw` operand reads (§ `switch`, step
/// 1): the variable-name owner proves the text is exactly one reference
/// under its complete config, and the name holds none of `{`,
/// `}` or `\`, the three characters on which the release close rules and
/// the name readers can disagree — so a backslash-bearing `${…}` subject,
/// which `Raw` exists to carry intact under either rule, stays `Raw` and
/// decides nothing. Any other `Raw` text is never read as a variable.
pub(crate) fn whole_variable_operand(text: &str, config: LexerConfig) -> Option<&str> {
    tcl_syntax::naming::whole_variable_reference_literal_name(text, config)
        .filter(|name| !name.contains(['{', '}', '\\']))
}
