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

//! Original namespace string compiler operands and counted string instructions.

use crate::native_compilation::NativeCompilationWordShape as Shape;
use crate::native_compiler_word_projection::{
    NativeCompilerWordOperand, project_native_compiler_words,
};
use crate::native_compiler_words::NativeCompilerWords;
use tcl_dialect::TclVersion;

/// Selected namespace compiler string operation, without registration authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeNamespaceStringOperation {
    /// Original last-separator search followed by the native character range.
    Tail,
    /// Original separator-run scan followed by the native prefix range.
    Qualifiers,
}

impl NativeNamespaceStringOperation {
    /// Actual selected private compiler registration, without lookup authority.
    #[must_use]
    pub const fn implementation(
        self,
    ) -> crate::native_compilation::NativeCompilerImplementationLookup {
        match self {
            Self::Tail => NAMESPACE_TAIL_IMPLEMENTATION,
            Self::Qualifiers => NAMESPACE_QUALIFIERS_IMPLEMENTATION,
        }
    }
}

/// One original operand followed by an independently selected compiler program.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NativeNamespaceStringInstruction {
    /// Selected native compiler program.
    pub operation: NativeNamespaceStringOperation,
    /// Original source operand or native parser literal expansion member.
    pub operand: NativeCompilerWordOperand,
}

/// Actual private Tail compiler registration, independent of mutable spelling.
pub const NAMESPACE_TAIL_IMPLEMENTATION:
    crate::native_compilation::NativeCompilerImplementationLookup =
    crate::native_compilation::NativeCompilerImplementationLookup {
        ensemble: "::namespace",
        member: "tail",
        slot: "::tcl::namespace::tail",
        command: "namespace",
        prepended: &["tail"],
    };

/// Actual private Qualifiers compiler registration, independent of spelling.
pub const NAMESPACE_QUALIFIERS_IMPLEMENTATION:
    crate::native_compilation::NativeCompilerImplementationLookup =
    crate::native_compilation::NativeCompilerImplementationLookup {
        ensemble: "::namespace",
        member: "qualifiers",
        slot: "::tcl::namespace::qualifiers",
        command: "namespace",
        prepended: &["qualifiers"],
    };

/// Project the original one-operand compiler program. The caller independently
/// authenticates its registered token, compiler hook and implementation path.
#[must_use]
pub fn compile_native_namespace_string(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    operation: NativeNamespaceStringOperation,
    version: TclVersion,
) -> Option<NativeNamespaceStringInstruction> {
    if version < TclVersion::V8_6 || operand_from == 0 {
        return None;
    }
    let projected = project_native_compiler_words(words, version).ok()?;
    let [operand] = projected.get(operand_from..)? else {
        return None;
    };
    if matches!(operand.shape, Shape::Expanded | Shape::Opaque) {
        return None;
    }
    Some(NativeNamespaceStringInstruction {
        operation,
        operand: operand.operand.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_namespace_qualifiers_declines_arity_and_unresolved_expansion() {
        // naming.namespace.original-counted-qualifiers-compiler-and-runtime
        // docs/design/analysis/name-resolution-proofs/original-counted-qualifiers-compiler-and-runtime.md
        for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
            let dialect = tcl_native_model::InvocationDialect::for_version(version);
            for source in [
                b"namespace qualifiers".as_slice(),
                b"namespace qualifiers a b",
                b"namespace qualifiers {*}$values",
            ] {
                let parsed = tcl_lexer::native_script_words_in(
                    tcl_lexer::SourceImage::native(source),
                    tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
                    tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
                )
                .unwrap();
                let words = NativeCompilerWords::capture(
                    &parsed.commands[0].words,
                    dialect.native_string_protocol().unwrap(),
                )
                .unwrap();
                assert!(
                    compile_native_namespace_string(
                        &words,
                        2,
                        NativeNamespaceStringOperation::Qualifiers,
                        version
                    )
                    .is_none()
                );
            }
        }
    }
}
