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

//! C9 String-range compiler coordinates over original compile-known indices.

use crate::native_compilation::NativeCompilerImplementationLookup;
use crate::native_compilation::{
    NativeBodyCompilation, NativeCompilationContext, NativeCompilationGuard, NativeCompilationMode,
    NativeCompilationSelection, NativeCompilationSpec, NativeCompilationWordShape as Shape,
};
use crate::native_compiler_word_projection::{
    NativeCompilerWordOperand, project_native_compiler_words,
};
use crate::native_compiler_words::NativeCompilerWords;
use crate::native_scalar_compilation::NativeScalarScope;
use tcl_dialect::TclVersion;
use tcl_syntax::native_compiled_index::NativeCompiledListRange;

/// The original private `string range` worker its compiler names.
pub const STRING_RANGE_IMPLEMENTATION: NativeCompilerImplementationLookup =
    NativeCompilerImplementationLookup {
        ensemble: "::string",
        member: "range",
        slot: "::tcl::string::range",
        command: "string",
        prepended: &["range"],
    };

/// Original compiler action after preparing the subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeStringRangeOperation {
    /// POP the prepared subject and PUSH the compiled empty literal, without a getter.
    Empty,
    /// `STR_RANGE_IMM`; the empty-subject branch keeps that original stack object.
    Immediate(NativeCompiledListRange),
    /// `nonConstantIndices`: push both original index words, then `STR_RANGE`.
    Indices {
        /// The original first-index word.
        first: NativeCompilerWordOperand,
        /// The original last-index word.
        last: NativeCompilerWordOperand,
    },
}

/// Compile-known coordinates grant no current command or interpreter authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeStringRangeInstruction {
    /// The original subject, including its independently retained expansion member.
    pub operand: NativeCompilerWordOperand,
    /// Exact original compiler outcome, independent of runtime value contents.
    pub operation: NativeStringRangeOperation,
}

impl NativeStringRangeInstruction {
    /// Original words the recipe compiles, in order.
    #[must_use]
    pub fn compiled_words(&self) -> Vec<NativeCompilerWordOperand> {
        let mut words = vec![self.operand.clone()];
        if let NativeStringRangeOperation::Indices { first, last } = &self.operation {
            words.extend([first.clone(), last.clone()]);
        }
        words
    }
}

/// Select only the represented C9 literal-index compiler branch.
#[must_use]
pub fn select_original(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    scope: NativeScalarScope,
    version: TclVersion,
    spec: NativeCompilationSpec,
    context: NativeCompilationContext,
) -> NativeCompilationSelection {
    if spec.grammar != crate::native_compilation::NativeCompilationGrammar::StringRange(scope)
        || context.mode != NativeCompilationMode::BytecodeObject
        || spec.operation != crate::SemanticOperationId::Invoke
        || spec.body != NativeBodyCompilation::Inherit
    {
        return NativeCompilationSelection::Unknown;
    }
    // C8.4's TclCompileStringCmd compiles `range` out of line, and C8.5's
    // string ensemble has no member compiler; both invoke the command.
    if version < TclVersion::V8_6 {
        return NativeCompilationSelection::Generic;
    }
    if compile_native_string_range(words, operand_from, scope, version).is_none() {
        return NativeCompilationSelection::Unknown;
    }
    NativeCompilationSelection::Inline {
        operation: spec.operation,
        guard: NativeCompilationGuard::BeforeArguments,
    }
}

/// Project the C8.6+ index-encoding branch from complete original words.
/// Uncertain index widths and releases without the compiler retain refusal.
#[must_use]
pub fn compile_native_string_range(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    scope: NativeScalarScope,
    version: TclVersion,
) -> Option<NativeStringRangeInstruction> {
    if version < TclVersion::V8_6
        || words.source_protocol() != tcl_syntax::native_string::NativeStringProtocol::C(version)
        || operand_from == 0
        || words
            .shapes()
            .iter()
            .any(|shape| matches!(shape, Shape::Opaque | Shape::Expanded))
    {
        return None;
    }
    let projected = project_native_compiler_words(words, version).ok()?;
    let public = scope == NativeScalarScope::PublicMember;
    if public
        && (!matches!(
            projected.get(operand_from)?.shape,
            Shape::Literal | Shape::QuotedLiteral | Shape::BracedLiteral
        ) || projected.get(operand_from)?.literal.as_deref() != Some(b"range"))
    {
        return None;
    }
    let from = operand_from.checked_add(usize::from(public))?;
    let [subject, first, last] = projected.get(from..)? else {
        return None;
    };
    let indices = NativeStringRangeOperation::Indices {
        first: first.operand.clone(),
        last: last.operand.clone(),
    };
    let after = if version < TclVersion::V9_0 {
        i32::MAX
    } else {
        -1
    };
    let operation = match index_token(first, version, 0, after)? {
        IndexToken::Dynamic => indices,
        IndexToken::Constant(first) if first.encoded() == after => {
            NativeStringRangeOperation::Empty
        }
        IndexToken::Constant(first) => match index_token(last, version, -1, -2)? {
            IndexToken::Dynamic => indices,
            IndexToken::Constant(last) if last.encoded() == -1 => NativeStringRangeOperation::Empty,
            IndexToken::Constant(last) => {
                NativeStringRangeOperation::Immediate(NativeCompiledListRange { first, last })
            }
        },
    };
    Some(NativeStringRangeInstruction {
        operand: subject.operand.clone(),
        operation,
    })
}

/// `TclGetIndexFromToken`'s outcome for one original index word.
enum IndexToken {
    Constant(tcl_syntax::native_compiled_index::NativeCompiledListIndex),
    /// The non-constant branch: the word is pushed for `STR_RANGE`.
    Dynamic,
}

/// `None` keeps refusal where the encoded width is not known.
fn index_token(
    word: &crate::native_compiler_word_projection::NativeProjectedCompilerWord,
    version: TclVersion,
    before: i32,
    after: i32,
) -> Option<IndexToken> {
    let Some(text) = word
        .literal
        .as_deref()
        .and_then(|literal| std::str::from_utf8(literal).ok())
    else {
        return Some(IndexToken::Dynamic);
    };
    Some(
        tcl_cmd_core::index::compiled_list_bound_in(text, version, before, after)
            .ok()?
            .map_or(IndexToken::Dynamic, IndexToken::Constant),
    )
}
