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

//! Recursive IR and expression tree helpers for the CFG builder.
//!
//! These extract variable definitions from structured IR scripts and
//! expression trees. Used at `catch`/`try` merge points to
//! conservatively invalidate variables that may have been partially
//! modified before an exception, and at condition sites to track
//! definitions produced by command substitutions.

mod materialized_footprint;
pub use materialized_footprint::expression_possible_writes_with_metadata_context;
pub use materialized_footprint::script_value_name_ownership_with_metadata_context;
pub use materialized_footprint::script_value_possible_writes_with_metadata_context;
pub(crate) use materialized_footprint::{
    ReadScope, command_possible_footprint_with_metadata_context,
    command_possible_reads_with_metadata_context, footprint_command_words,
    immediate_same_frame_script_values,
};

#[cfg(test)]
use tcl_lexer::{LexerConfig, SourceMap};

pub use crate::command_binding::ir::ExecutionNamespace;
#[cfg(test)]
use crate::command_binding::ir::{CommandTokens, Statement};
#[cfg(test)]
use tcl_expr::ast::ExprNode;

mod command_words;
mod evaluated_substitutions;
mod nested_bodies;
mod structural_bodies;
mod substitution_inventory;
mod substitution_surfaces;
mod variable_effects;

use command_words::command_words;
#[cfg(test)]
use command_words::command_written_spans;
pub use command_words::{CommandWord, tokenise_command_words};
pub use evaluated_substitutions::EvaluatedCommandSubstitutions;
pub use evaluated_substitutions::ResolvedEmbeddedHead;
pub use evaluated_substitutions::evaluated_command_substitutions;
pub use evaluated_substitutions::evaluated_command_substitutions_with_heads;
pub use evaluated_substitutions::evaluated_command_substitutions_with_heads_and_metadata_context;
pub use evaluated_substitutions::evaluated_command_substitutions_with_metadata_context;
pub use evaluated_substitutions::evaluated_command_substitutions_with_replay;
pub use evaluated_substitutions::evaluated_command_substitutions_with_replay_and_metadata_context;
pub use evaluated_substitutions::expression_command_substitutions;
pub use evaluated_substitutions::expression_command_substitutions_with_replay_and_metadata_context;
pub(crate) use evaluated_substitutions::in_frame_expression_arg_indices;
pub use nested_bodies::nested_bodies;
pub use nested_bodies::nested_execution_bodies;
pub use nested_bodies::{any_command_head_in_receiver, requires_runtime_command_namespace};
pub use structural_bodies::structural_body_indices;
pub use substitution_inventory::invocation_facts;
pub use substitution_inventory::invocation_facts_from_tokens;
pub use substitution_inventory::original_substitution_invocations;
pub use substitution_inventory::statement_needs_original_substitution_inventory;
use substitution_surfaces::collect_expr_command_surface_refs;
pub use substitution_surfaces::collect_expr_commands;
pub use substitution_surfaces::evaluated_command_substitution_surfaces;
pub use substitution_surfaces::expr_has_command;
pub use substitution_surfaces::expression_command_substitution_surfaces;
pub use variable_effects::VariableWriteEffects;
pub use variable_effects::condition_substituted_reads;
pub use variable_effects::original_invocation_possible_name_writes;
pub use variable_effects::original_statement_possible_name_writes;
pub use variable_effects::standalone_typed_statement_writes_are_covered;
pub use variable_effects::structural_variable_write_projection;
pub use variable_effects::variable_read_effects_from_commands;
pub use variable_effects::variable_write_effects_from_commands;
pub use variable_effects::{defs_from_expr, defs_from_ir_script};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod original_written_source_tests;
