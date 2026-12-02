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

//! Original scalar compiler operands and their actual registration scopes.

use crate::SemanticOperationId;
use crate::native_compilation::{
    NativeCompilationGuard, NativeCompilationSelection, NativeCompilationWordShape as Shape,
    NativeCompilerImplementationLookup, NativeNamedInvocationProtocol,
};
use crate::native_compiler_word_projection::{
    NativeCompilerWordOperand, project_native_compiler_words,
};
use crate::native_compiler_words::NativeCompilerWords;
use tcl_dialect::TclVersion;

/// Original argument vector accepted by an independently retained compiler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeScalarScope {
    /// The monolithic/public String compiler receives the original member word.
    PublicMember,
    /// The actual private registration receives only its scalar operands.
    PrivateOperands,
}

/// Native stack instruction, independent of any mutable runtime handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeScalarOperation {
    /// Compare two original strings through the selected native equality law.
    StringEqual,
    /// Reach the original character-length accessor.
    StringLength,
    /// C8.6+ non-strict ASCII `STR_CLASS` over one original subject.
    StringIsAscii,
    /// Reach the original list-length accessor.
    ListLength,
}

impl NativeScalarOperation {
    /// Number of actual original stack operands consumed by this instruction.
    #[must_use]
    pub const fn arity(self) -> usize {
        match self {
            Self::StringEqual => 2,
            Self::StringLength | Self::StringIsAscii | Self::ListLength => 1,
        }
    }

    /// What the compiler pushes in this instruction's place when it knows
    /// every operand (`TclWordKnownAtCompileTime`: a simple word in 8.4, a
    /// static backslash word too from 8.5), and the representation that
    /// value carries; `None` where the instruction runs. 8.4 to 9.0 push the
    /// length of a known string as a literal, a pure string whose pooled
    /// object may carry anything (tclCompCmds.c `STR_LENGTH`,
    /// `TclCompileStringLenCmd`); 9.1 pushes an integer object.
    #[must_use]
    pub fn compiled_constant(
        self,
        operands: &[Shape],
        version: TclVersion,
    ) -> Option<crate::value_transfer::RepresentationEvidence> {
        use crate::value_transfer::RepresentationEvidence;
        let Self::StringLength = self else {
            return None;
        };
        let [operand] = operands else {
            return None;
        };
        let known = matches!(
            operand,
            Shape::Literal | Shape::QuotedLiteral | Shape::BracedLiteral
        ) || (*operand == Shape::BackslashLiteral && version >= TclVersion::V8_5);
        known.then_some(if version >= TclVersion::V9_1 {
            RepresentationEvidence::Constructed(crate::TclType::Int)
        } else {
            RepresentationEvidence::Unknown
        })
    }

    /// Actual private String compiler registration, absent for list length.
    #[must_use]
    pub const fn implementation(self) -> Option<&'static NativeCompilerImplementationLookup> {
        match self {
            Self::StringEqual => Some(&STRING_EQUAL_IMPLEMENTATION),
            Self::StringLength => Some(&STRING_LENGTH_IMPLEMENTATION),
            Self::StringIsAscii => {
                Some(&crate::native_string_is_compilation::STRING_IS_IMPLEMENTATION)
            }
            Self::ListLength => None,
        }
    }
}

/// Chronological original operands; getters run only after every operand is evaluated.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NativeScalarInstruction {
    /// Selected native opcode behavior.
    pub operation: NativeScalarOperation,
    /// Exact original words or original static expansion member receipts.
    pub operands: Vec<NativeCompilerWordOperand>,
    /// Each operand's value when the compiler knows it (`TclWordKnownAtCompileTime`).
    pub literals: Vec<Option<Vec<u8>>>,
}

/// Genuine original private String equality registration.
pub const STRING_EQUAL_IMPLEMENTATION: NativeCompilerImplementationLookup =
    NativeCompilerImplementationLookup {
        ensemble: "::string",
        member: "equal",
        slot: "::tcl::string::equal",
        command: "string",
        prepended: &["equal"],
    };
/// Genuine original private String character-length registration.
pub const STRING_LENGTH_IMPLEMENTATION: NativeCompilerImplementationLookup =
    NativeCompilerImplementationLookup {
        ensemble: "::string",
        member: "length",
        slot: "::tcl::string::length",
        command: "string",
        prepended: &["length"],
    };

/// Select the actual compiler's argument geometry. This grants no registration
/// or native issuer authority; its caller independently retains both.
#[must_use]
pub fn select_original(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    operation: NativeScalarOperation,
    scope: NativeScalarScope,
    version: TclVersion,
    semantic: SemanticOperationId,
) -> NativeCompilationSelection {
    use NativeCompilationSelection as Selection;
    // StringIs needs its independent compile-known class gate before it
    // can become a one-subject scalar instruction.
    if operation == NativeScalarOperation::StringIsAscii {
        return Selection::Unknown;
    }
    let Ok(projected) = project_native_compiler_words(words, version) else {
        return Selection::Unknown;
    };
    if operand_from == 0 {
        return Selection::Unknown;
    }
    let public = scope == NativeScalarScope::PublicMember;
    if public {
        let Some(lookup) = operation.implementation() else {
            return Selection::Unknown;
        };
        if !projected.get(operand_from).is_some_and(|member| {
            matches!(
                member.shape,
                Shape::Literal | Shape::QuotedLiteral | Shape::BracedLiteral
            ) && (version != TclVersion::V8_4 || member.shape == Shape::Literal)
                && member.literal.as_deref().is_some_and(|bytes| {
                    !bytes.is_empty() && lookup.member.as_bytes().starts_with(bytes)
                })
        }) {
            return Selection::Generic;
        }
    } else if operation != NativeScalarOperation::ListLength && version == TclVersion::V8_4 {
        return Selection::Generic;
    }
    let from = operand_from + usize::from(public);
    let Some(operands) = projected.get(from..) else {
        return Selection::Unknown;
    };
    if operands
        .iter()
        .any(|operand| operand.shape == Shape::Opaque)
    {
        return Selection::Unknown;
    }
    if operands
        .iter()
        .any(|operand| operand.shape == Shape::Expanded)
    {
        return Selection::Generic;
    }
    if operands.len() == operation.arity() {
        return Selection::Inline {
            operation: semantic,
            guard: if version == TclVersion::V8_4 {
                NativeCompilationGuard::ChunkEntry
            } else {
                NativeCompilationGuard::BeforeArguments
            },
        };
    }
    if operation == NativeScalarOperation::ListLength && version == TclVersion::V8_4 {
        return Selection::CompileError;
    }
    if public && version >= TclVersion::V8_6 {
        return Selection::NamedInvocation {
            lookup: operation.implementation().expect("public String compiler"),
            arguments_from: from - 1,
            protocol: NativeNamedInvocationProtocol::EnsembleRewrite,
        };
    }
    Selection::Generic
}

/// Project only the independently admitted inline geometry onto original stack operands.
#[must_use]
pub fn compile_native_scalar(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    operation: NativeScalarOperation,
    scope: NativeScalarScope,
    version: TclVersion,
) -> Option<NativeScalarInstruction> {
    if !matches!(
        select_original(
            words,
            operand_from,
            operation,
            scope,
            version,
            SemanticOperationId::Invoke
        ),
        NativeCompilationSelection::Inline { .. }
    ) {
        return None;
    }
    let projected = project_native_compiler_words(words, version).ok()?;
    let from = operand_from + usize::from(scope == NativeScalarScope::PublicMember);
    let operands = projected.get(from..)?;
    Some(NativeScalarInstruction {
        operation,
        operands: operands
            .iter()
            .map(|operand| operand.operand.clone())
            .collect(),
        literals: operands
            .iter()
            .map(|operand| operand.literal.clone())
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_length_is_a_literal_before_9_1() {
        use crate::value_transfer::RepresentationEvidence;
        let length = NativeScalarOperation::StringLength;
        for version in [
            TclVersion::V8_4,
            TclVersion::V8_5,
            TclVersion::V8_6,
            TclVersion::V9_0,
        ] {
            for shape in [Shape::Literal, Shape::QuotedLiteral, Shape::BracedLiteral] {
                assert_eq!(
                    length.compiled_constant(&[shape], version),
                    Some(RepresentationEvidence::Unknown),
                    "{version:?} {shape:?}"
                );
            }
            assert_eq!(
                length.compiled_constant(&[Shape::Substituted], version),
                None
            );
        }
        assert_eq!(
            length.compiled_constant(&[Shape::BackslashLiteral], TclVersion::V8_4),
            None
        );
        assert_eq!(
            length.compiled_constant(&[Shape::BackslashLiteral], TclVersion::V8_6),
            Some(RepresentationEvidence::Unknown)
        );
        assert_eq!(
            length.compiled_constant(&[Shape::Literal], TclVersion::V9_1),
            Some(RepresentationEvidence::Constructed(crate::TclType::Int))
        );
        assert_eq!(
            NativeScalarOperation::ListLength
                .compiled_constant(&[Shape::Literal], TclVersion::V8_6),
            None
        );
    }
}
