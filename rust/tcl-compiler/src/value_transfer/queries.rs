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

use tcl_lexer::LexerConfig;

mod dict_bodies;
mod proven_values;
mod resolved_calls;
mod templates_and_selections;

pub(super) use crate::command_binding::source_word_plans::Prior;
pub use crate::command_binding::source_word_plans::{SourceWord, literal_template_plan};
pub(crate) use crate::command_binding::source_word_plans::{StructureInputs, source_template_plan};
pub(crate) use dict_bodies::{
    DictBinder, dict_body_operand_with_metadata_context, dict_body_with_metadata_context,
};
pub(super) use proven_values::written_before;
pub use proven_values::{
    StatementId, SubstitutionHost, proven_return_word_value, proven_substituted_word_value,
    proven_word_value, return_command_tokens, substitution_calls,
};
pub(crate) use proven_values::{
    proven_return_word_value_with_facts, proven_substituted_word_value_with_facts,
    proven_word_value_with_facts,
};
pub(crate) use resolved_calls::{
    cell_update_range_model, resolved_body_absorbs_completion, resolved_cell_update,
    resolved_iteration_plan, resolved_literal_semantics, selected_iteration_plan,
    typed_incr_creates_absent,
};
pub(crate) use templates_and_selections::{WordForm, literal_selection, statement_selection};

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
