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

//! Refactoring proposals in byte-offset space.
//!
//! Extract or inline procedures and variables, convert if/switch chains or
//! data-group mappings, and regroup expressions. Providers return a titled
//! set of edits, a disabled reason, or no proposal for the selected source.
//! Providers that need analysis take it from the host.

mod brace_expr;
mod datagroup;
pub mod equality_source;
mod expression_parens;
mod extract_proc;
mod extract_variable;
mod if_to_switch;
mod inline_proc;
mod inline_variable;
pub mod source_rewrite;
pub mod source_subject;
mod switch_to_dict;

use tcl_ide_model::source_command::{find_command_at, find_original_command_at};
use tcl_ide_model::source_walk::{FrameWalk, VariableReference};

pub use brace_expr::brace_expr;
pub use datagroup::{
    data_group_tcl, extract_to_datagroup, extract_to_datagroup_from_if,
    extract_to_datagroup_from_switch, extract_to_datagroup_with_analysis,
};
pub use expression_parens::{parenthesise_expression, remove_redundant_parens};
pub use extract_proc::{extract_proc, extract_proc_rename_command_for_analysis};
pub use extract_variable::extract_variable;
pub use if_to_switch::if_to_switch;
pub use inline_proc::{inline_proc, inline_proc_in_program};
pub use inline_variable::{inline_variable, inline_variable_in_program};
pub use switch_to_dict::switch_to_dict;
pub use tcl_ide_names::refactor_edit::RefactorEdit;

/// A generated data-group artefact (separate from the iRule edits).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataGroupDefinition {
    /// Data-group name.
    pub name: String,
    /// Value type: `"string"`, `"ip"`, or `"integer"`.
    pub value_type: String,
    /// `(key, value)` records (value empty for a pure membership group).
    pub records: Vec<(String, String)>,
}

/// The outcome of a refactoring transform — a titled set of edits plus
/// the LSP code-action kind.
///
/// Explicit Logical source-authoring recipes are conditional authored source
/// proposals. Their enabled edits retain current source intent, original
/// correspondence and purpose-specific guards, not an unconditional runtime
/// equivalence, completed store/value, observer or reached-frame certificate.
/// These unresolved obligations remain with the source-authoring purpose; the
/// separate Native and execution-preserving rewrite admission APIs are unchanged.
///
/// `data_group` carries the rendered tmsh definition for the
/// extract-to-datagroup transform and is `None` for every other
/// transform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refactoring {
    /// Title shown in the editor.
    pub title: String,
    /// Edits, in byte-offset space.  Empty when [`Self::disabled`] is set —
    /// a refused refactoring has nothing to apply.
    pub edits: Vec<RefactorEdit>,
    /// LSP code-action kind dotted string (`refactor.extract`, …).
    pub kind: crate::ActionKind,
    /// Generated data-group definition, when this is an
    /// extract-to-datagroup result.
    pub data_group: Option<DataGroupDefinition>,
    /// Why this refactoring cannot be applied here, when it cannot.
    ///
    /// An execution-preserving transform that finds its subject but *cannot
    /// preserve behaviour* says so rather than vanishing: the reason is surfaced
    /// as the code action's LSP `disabled.reason`, so the editor greys the entry
    /// out and explains itself. Explicit Logical source-authoring recipes instead
    /// retain conditional source intent and its unresolved runtime obligations,
    /// as described on [`Refactoring`]; they do not turn that intent into an
    /// execution-equivalence certificate. A failed source recipe emits no edits.
    /// Silently offering nothing leaves a user unable to tell "this refactoring
    /// does not apply here" from "this refactoring is broken".
    pub disabled: Option<String>,
}

impl Refactoring {
    /// Apply this batch to the source it was authored against.
    ///
    /// # Errors
    /// Returns an error for an invalid or overlapping source range.
    pub fn try_apply(&self, source: &str) -> Result<String, tcl_lexer::SourceEditError> {
        let edits: Vec<_> = self
            .edits
            .iter()
            .map(|edit| tcl_lexer::SourceEdit {
                span: edit.start as usize..edit.end as usize,
                text: edit.new_text.clone(),
            })
            .collect();
        tcl_lexer::apply_edits(source, &edits)
    }

    /// Check the actual replacement span after applying a single-edit proposal.
    pub fn check_replacement(
        &self,
        source: &str,
        check: impl FnOnce(&str) -> Option<()>,
    ) -> Option<()> {
        let [edit] = self.edits.as_slice() else {
            return None;
        };
        let after = self.try_apply(source).ok()?;
        let start = edit.start as usize;
        check(after.get(start..start.checked_add(edit.new_text.len())?)?)
    }
}
pub use source_rewrite::reindent_body;

/// Leading-whitespace indent of `line`.
#[must_use]
pub fn line_indent(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}
