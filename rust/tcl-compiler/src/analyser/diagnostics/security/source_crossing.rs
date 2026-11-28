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

//! Existing frame/interpreter advice over original selected source operands.

use crate::analyser::diagnostic_registry::{
    OriginalDiagnosticInvocation, RegistrySourceDiagnosticKind,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use tcl_core_types::DiagCode;
use tcl_registry::{Traits, arg_role::ArgRole};

/// Original possible script/command positions. The selected metadata and option
/// horizon describe source advice; they establish no target interpreter or frame.
fn interpreter_script_arguments(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Option<(&'static str, Vec<usize>, bool)> {
    use tcl_registry::resolved_invocation::AuthoredSourceOptionBoundary as Boundary;

    let selected = schema.authored_source_descriptors();
    let member = selected.subcommand?;
    if !selected
        .command
        .taint_interp_eval_subcommands
        .contains(&member.name)
    {
        return None;
    }
    let count = schema.words.arguments().exact_argv_len()?;
    let (roles, complete) = schema.authored_source_argument_roles();
    // An unknown payload can leave the generic role resolver incomplete.
    // The selected option grammar below independently retains its fixed
    // prefix, widths and original possible command boundary.
    let bodies = if complete {
        roles
            .into_iter()
            .filter_map(|(index, role)| {
                (role == ArgRole::Body)
                    .then_some(schema.semantics.argument_offset + usize::from(index))
            })
            .filter(|index| *index < count)
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    if let Some(first) = bodies.first().copied() {
        let concatenates = schema
            .semantics
            .traits
            .contains(Traits::SCRIPT_CONCATENATES_ARGS);
        return Some((
            member.name,
            if concatenates {
                (first..count).collect()
            } else {
                bodies
            },
            concatenates,
        ));
    }
    let scan = schema.authored_source_diagnostic_options()?;
    if scan
        .options
        .iter()
        .any(|option| !option.available || option.values.is_none())
    {
        return None;
    }
    let command = match scan.boundary {
        // A computed boundary retains the possibility of a command operand;
        // it does not prove that an earlier option loop accepts this value.
        Boundary::Positional(index) | Boundary::Dynamic(index) => index,
        Boundary::Terminator(index) => index.checked_add(1)?,
        Boundary::Unknown(_)
        | Boundary::Ambiguous { .. }
        | Boundary::End
        | Boundary::Indeterminate => return None,
    };
    (command < count).then_some((member.name, vec![command], false))
}

impl Analyser {
    pub(in crate::analyser) fn emit_w301_uplevel_injection(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if !original.matches_analysis(&self.result, &self.source) {
            return;
        }
        let logical = self.result.allows_retained_logical_declaration_advice();
        let Some(ranges) = original
            .with_schema(|schema| {
                schema
                    .semantics
                    .traits
                    .contains(
                        Traits::SCRIPT_CONCATENATES_ARGS
                            | Traits::TAINT_SINK
                            | Traits::EVALUATES_IN_SHIFTED_FRAME,
                    )
                    .then(|| {
                        if logical {
                            schema.authored_logical_source_frame_script_arguments()
                        } else {
                            schema.authored_source_frame_script_arguments()
                        }
                    })
                    .flatten()
            })
            .flatten()
        else {
            return;
        };
        for mut arguments in ranges {
            let multiple = arguments.len() > 1;
            let Some((argument, word)) = arguments.find_map(|argument| {
                let word = original.word(argument)?;
                super::super::usage::original_word_has_substitution(word)
                    .then_some((argument, word))
            }) else {
                continue;
            };
            if !multiple
                && (self.original_canonical_list_substitution(word)
                    || matches!(word.tokens(), [token] if token.kind == tcl_lexer::TokenType::Var))
            {
                continue;
            }
            let Some(subject) =
                original.subject(RegistrySourceDiagnosticKind::ScriptReparse, Some(argument))
            else {
                continue;
            };
            let command = original.command();
            let message = if multiple {
                format!(
                    "{command} with multiple arguments concatenates them into a script (like eval). Use a single braced body or {{*}}$cmdList to avoid injection."
                )
            } else {
                format!(
                    "{command} with an unbraced script argument may cause double substitution. Use braces: {command} 1 {{...}}"
                )
            };
            self.result.diagnostics.push(
                Diagnostic::new(DiagCode::W301, word.span(), message, Severity::Warning)
                    .with_subject(subject),
            );
            break;
        }
    }

    pub(in crate::analyser) fn emit_w312_interp_eval_injection(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if !original.matches_analysis(&self.result, &self.source) {
            return;
        }
        let Some((member, arguments, concatenates)) =
            original.with_schema(interpreter_script_arguments).flatten()
        else {
            return;
        };
        let multiple = concatenates && arguments.len() > 1;
        let Some((argument, word)) = arguments.into_iter().find_map(|argument| {
            let word = original.word(argument)?;
            super::super::usage::original_word_has_substitution(word).then_some((argument, word))
        }) else {
            return;
        };
        if !multiple && self.original_canonical_list_substitution(word) {
            return;
        }
        let Some(subject) =
            original.subject(RegistrySourceDiagnosticKind::ScriptReparse, Some(argument))
        else {
            return;
        };
        let command = original.command();
        let message = if multiple {
            format!(
                "{command} {member} with multiple arguments concatenates them into a script (like eval). Use a single braced body to avoid injection."
            )
        } else {
            format!(
                "{command} {member} with an unbraced script argument may cause code injection. Use braces: {command} {member} $child {{...}}"
            )
        };
        self.result.diagnostics.push(
            Diagnostic::new(DiagCode::W312, word.span(), message, Severity::Warning)
                .with_subject(subject),
        );
    }
}
