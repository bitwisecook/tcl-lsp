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

//! Variable words related by the rules of their frame alone.

use tcl_binding::registry_invocation::source_structure::source_registry_words;
use tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableOccurrence;
use tcl_diagnostics::analyser::{AnalysisResult, VariableNameOperand, VariableNameOperandKind};
use tcl_ide_model::executable_regions::visit_analysis_executable_commands;
use tcl_registry::ArgRole;

/// [`AnalysisResult::named_variable_occurrences`] with every word that a
/// command the source runs takes as a variable name.
#[must_use]
pub fn named_occurrences(analysis: &AnalysisResult) -> Vec<SignatureSourceVariableOccurrence> {
    analysis.named_variable_occurrences(&variable_operands(analysis))
}

pub(crate) fn variable_operands(analysis: &AnalysisResult) -> Vec<VariableNameOperand> {
    let (Some(input), Some(source)) = (
        analysis.resolved_input.as_ref(),
        analysis
            .retained_command_realm()
            .and_then(|realm| realm.original_source_image())
            .and_then(|image| std::str::from_utf8(image.bytes()).ok()),
    ) else {
        return Vec::new();
    };
    let context = input.context_registry();
    let mut operands = Vec::new();
    visit_analysis_executable_commands(source, analysis, &mut |command, _, _| {
        let Some(words) = source_registry_words(source, analysis, command) else {
            return false;
        };
        let (roles, links) = words
            .with_source_schema(&context, |schema| {
                (
                    words.written_argument_roles(),
                    schema.frame_effect().is_some(),
                )
            })
            .unwrap_or_default();
        operands.extend(roles.into_iter().filter_map(|(index, role)| {
            let kind = match role {
                ArgRole::VarRead => VariableNameOperandKind::Read,
                ArgRole::VarWrite if links => VariableNameOperandKind::Link,
                ArgRole::VarWrite => VariableNameOperandKind::Write,
                ArgRole::LoopVarList => VariableNameOperandKind::WriteList,
                _ => return None,
            };
            Some(VariableNameOperand {
                span: command.argv.get(index + 1)?.span,
                kind,
            })
        }));
        false
    });
    operands
}
