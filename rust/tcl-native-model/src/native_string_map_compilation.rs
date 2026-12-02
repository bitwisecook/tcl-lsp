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

//! `TclCompileStringMapCmd` (C8.6, C9.0 and C9.1).
//!
//! A compile-known two-element map emits its key and replacement literals,
//! the subject word and `STR_MAP`; an empty key pushes only the subject. A
//! dynamic, malformed or other-length map selects `TclCompileBasic2ArgCmd`.
//! Any other word count fails the member compiler: the public ensemble then
//! invokes the implementation through `INVOKE_REPLACE`, while a direct call
//! of the private worker compiles as an ordinary invocation.

use crate::native_compilation::NativeCompilerImplementationLookup;
use crate::native_compilation::{
    NativeCompilationSelection, NativeCompilationWordShape as Shape, NativeNamedInvocationProtocol,
};
use crate::native_compiler_word_projection::NativeCompilerWordOperand;
use crate::native_compiler_words::NativeCompilerWords;
use crate::native_scalar_compilation::NativeScalarScope;
use tcl_dialect::TclVersion;

/// The original private `string map` worker its compiler names.
pub const STRING_MAP_IMPLEMENTATION: NativeCompilerImplementationLookup =
    NativeCompilerImplementationLookup {
        ensemble: "::string",
        member: "map",
        slot: "::tcl::string::map",
        command: "string",
        prepended: &["map"],
    };

/// The inline outcome of a compile-known two-element map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeStringMapInstruction {
    /// An empty key: only the original subject word is pushed.
    Identity(NativeCompilerWordOperand),
    /// Push the key and replacement literals and the subject, then `STR_MAP`.
    Pair {
        /// The map's first element.
        key: Vec<u8>,
        /// The map's second element.
        replacement: Vec<u8>,
        /// The original subject word.
        subject: NativeCompilerWordOperand,
    },
}

fn pair(map: &[u8], version: TclVersion) -> Option<[Vec<u8>; 2]> {
    let elements = tcl_syntax::list::split_native_list_bytes(
        map,
        tcl_syntax::native_string::NativeStringProtocol::C(version),
    )
    .ok()?;
    let [key, replacement] = elements.as_slice() else {
        return None;
    };
    Some([key.to_vec(), replacement.to_vec()])
}

/// Select the `string map` compiler from operand shapes and compile-known values.
#[must_use]
pub fn select(
    shapes: &[Shape],
    member: Option<&[u8]>,
    map: Option<&[u8]>,
    scope: NativeScalarScope,
    version: TclVersion,
) -> NativeCompilationSelection {
    use NativeCompilationSelection as Selection;
    if !matches!(
        version,
        TclVersion::V8_6 | TclVersion::V9_0 | TclVersion::V9_1
    ) {
        return Selection::Unknown;
    }
    let public = scope == NativeScalarScope::PublicMember;
    let from = usize::from(public);
    if public
        && (!shapes.first().is_some_and(|shape| {
            matches!(
                shape,
                Shape::Literal | Shape::QuotedLiteral | Shape::BracedLiteral
            )
        }) || member != Some(b"map"))
    {
        return Selection::Unknown;
    }
    let Some(operands) = shapes.get(from..) else {
        return Selection::Unknown;
    };
    if operands
        .iter()
        .any(|shape| matches!(shape, Shape::Opaque | Shape::Expanded))
    {
        return Selection::Unknown;
    }
    if operands.len() != 2 {
        return if public {
            Selection::NamedInvocation {
                lookup: &STRING_MAP_IMPLEMENTATION,
                arguments_from: from,
                protocol: NativeNamedInvocationProtocol::EnsembleRewrite,
            }
        } else {
            Selection::Generic
        };
    }
    let basic = Selection::NamedInvocation {
        lookup: &STRING_MAP_IMPLEMENTATION,
        arguments_from: from,
        protocol: NativeNamedInvocationProtocol::Direct,
    };
    let Some(map) = map else {
        return if operands[0] == Shape::Substituted {
            basic
        } else {
            Selection::Unknown
        };
    };
    if pair(map, version).is_none() {
        return basic;
    }
    Selection::Inline {
        operation: crate::SemanticOperationId::Invoke,
        guard: crate::native_compilation::NativeCompilationGuard::BeforeArguments,
    }
}

/// Select the `string map` compiler over its original words.
#[must_use]
pub fn select_original(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    scope: NativeScalarScope,
    version: TclVersion,
) -> NativeCompilationSelection {
    if words.source_protocol() != tcl_syntax::native_string::NativeStringProtocol::C(version) {
        return NativeCompilationSelection::Unknown;
    }
    let Some(shapes) = operand_from
        .checked_sub(1)
        .and_then(|_| words.shapes().get(operand_from..))
    else {
        return NativeCompilationSelection::Unknown;
    };
    let from = usize::from(scope == NativeScalarScope::PublicMember);
    select(
        shapes,
        words.literal(operand_from),
        words.literal(operand_from + from),
        scope,
        version,
    )
}

/// The inline instruction for a selected compile-known two-element map.
#[must_use]
pub fn instruction(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    scope: NativeScalarScope,
    version: TclVersion,
) -> Option<NativeStringMapInstruction> {
    if !matches!(
        select_original(words, operand_from, scope, version),
        NativeCompilationSelection::Inline { .. }
    ) {
        return None;
    }
    let map_index =
        operand_from.checked_add(usize::from(scope == NativeScalarScope::PublicMember))?;
    let subject_index = map_index.checked_add(1)?;
    words.original_words().get(subject_index)?;
    let subject = NativeCompilerWordOperand::Original(subject_index);
    let [key, replacement] = pair(words.literal(map_index)?, version)?;
    Some(if key.is_empty() {
        NativeStringMapInstruction::Identity(subject)
    } else {
        NativeStringMapInstruction::Pair {
            key,
            replacement,
            subject,
        }
    })
}
