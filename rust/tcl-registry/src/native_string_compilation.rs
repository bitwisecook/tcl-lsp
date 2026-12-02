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

//! Original C string-match compiler selection and ordered stack operands.

pub use tcl_native_model::native_string_compilation::*;

use crate::native_compilation::NativeCompilationWordShape;
use crate::native_compiler_words::NativeCompilerWords;
use crate::semantic_operation::SemanticOperationId;
use tcl_dialect::TclVersion;

impl crate::CommandRegistry {
    /// Refine an issued monolithic registration with its unchanged original member.
    ///
    /// The caller independently owns the live registration and hook prerequisites.
    /// C84's String compiler reads its original literal member token; modern
    /// ensembles select actual workers through their separate map and token recipe.
    #[must_use]
    pub fn native_compilation_for_original_registration(
        &self,
        identity: &str,
        words: &NativeCompilerWords<'_>,
        operand_from: usize,
        dialect: tcl_native_model::InvocationDialect,
    ) -> Option<crate::native_compilation::NativeCompilationSpec> {
        let registered = self.native_compilation_for_registration(identity, dialect)?;
        if registered.grammar != crate::native_compilation::NativeCompilationGrammar::Unresolved
            || dialect.family() != Some(tcl_dialect::model::Family::Tcl)
            || dialect.tcl_version != Some(TclVersion::V8_4)
        {
            return Some(registered);
        }
        self.original_monolithic_string_registration(identity, words, operand_from, dialect)
            .or(Some(registered))
    }

    fn original_monolithic_string_registration(
        &self,
        identity: &str,
        words: &NativeCompilerWords<'_>,
        operand_from: usize,
        dialect: tcl_native_model::InvocationDialect,
    ) -> Option<crate::native_compilation::NativeCompilationSpec> {
        let query = dialect.authoring_query()?;
        let registration = self.native_registration_exact_descriptor(identity, dialect)?;
        let monolithic_string = registration
            .resolve_subcommand_for_dialect("match", Some(query))
            .and_then(|member| member.native_compilation)
            .is_some_and(|compiler| {
                compiler.grammar
                    == crate::native_compilation::NativeCompilationGrammar::StringMatch(
                        NativeStringMatchScope::PublicMember,
                    )
            });
        if monolithic_string && c84_member_compiles_out_of_line(words, operand_from) {
            return Some(crate::native_compilation::NativeCompilationSpec {
                grammar: crate::native_compilation::NativeCompilationGrammar::NoHook,
                operation: SemanticOperationId::Invoke,
                body: crate::native_compilation::NativeBodyCompilation::Inherit,
            });
        }
        if words.shapes().get(operand_from) != Some(&NativeCompilationWordShape::Literal) {
            return None;
        }
        let member = core::str::from_utf8(words.literal(operand_from)?).ok()?;
        let selected = registration
            .resolve_subcommand_for_dialect(member, Some(query))?
            .native_compilation?;
        matches!(
            selected.grammar,
            crate::native_compilation::NativeCompilationGrammar::StringMatch(
                NativeStringMatchScope::PublicMember
            ) | crate::native_compilation::NativeCompilationGrammar::StringTrim { .. }
                | crate::native_compilation::NativeCompilationGrammar::StringEqual(
                    crate::native_scalar_compilation::NativeScalarScope::PublicMember
                )
                | crate::native_compilation::NativeCompilationGrammar::StringLength(
                    crate::native_scalar_compilation::NativeScalarScope::PublicMember
                )
                | crate::native_compilation::NativeCompilationGrammar::StringOperand {
                    scope: crate::native_scalar_compilation::NativeScalarScope::PublicMember,
                    ..
                }
        )
        .then_some(selected)
    }
}
