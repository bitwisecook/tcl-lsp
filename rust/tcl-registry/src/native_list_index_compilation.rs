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

//! Original C list-index compiler operands and immediate-index selection.

use crate::native_compilation::NativeCompilationWordShape as Shape;
use crate::native_compiler_word_projection::{
    NativeCompilerWordOperand, project_native_compiler_words,
};
use crate::native_compiler_words::NativeCompilerWords;
use tcl_dialect::TclVersion;
use tcl_syntax::native_compiled_index::NativeCompiledListIndex;

/// Exact native instruction after original operands have been evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeListIndexOperation {
    /// One original index object, including its native index-list fallback.
    Single,
    /// Original List plus this many total evaluated stack operands.
    Multi(u32),
    /// Compile-known native coordinate; no index object is evaluated or retained.
    Immediate(NativeCompiledListIndex),
}

/// Ordered parser operands of one independently admitted `ListIndex` compiler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeListIndexInstruction {
    /// List followed by each original index, excluding an immediate index.
    pub operands: Vec<NativeCompilerWordOperand>,
    /// Actual selected native stack operation.
    pub operation: NativeListIndexOperation,
}

/// Retain unavailable geometry or target-width evidence separately from a
/// malformed index, which the native compiler evaluates at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeListIndexUnavailable {
    /// Original parser vector or operand count is inconsistent.
    Geometry,
    /// Native compiler selection must have declined unresolved expansion.
    Expansion,
    /// Native immediate selection depends on unavailable container-size width.
    Encoding,
}

/// Select original `ListIndex` compilation after native parser expansion.
/// Registration and compilation context remain independent caller obligations.
#[must_use]
pub fn select_original(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    version: TclVersion,
    spec: crate::native_compilation::NativeCompilationSpec,
) -> crate::native_compilation::NativeCompilationSelection {
    use crate::native_compilation::NativeCompilationSelection as Selection;
    let Ok(projected) = project_native_compiler_words(words, version) else {
        return Selection::Unknown;
    };
    if operand_from == 0 {
        return Selection::Unknown;
    }
    let Some(arguments) = projected.get(operand_from..) else {
        return Selection::Unknown;
    };
    if arguments.is_empty() {
        return Selection::Generic;
    }
    match compile_native_list_index(words, operand_from, version) {
        Ok(_) => Selection::Inline {
            operation: spec.operation,
            guard: if version == TclVersion::V8_4 {
                crate::native_compilation::NativeCompilationGuard::ChunkEntry
            } else {
                crate::native_compilation::NativeCompilationGuard::BeforeArguments
            },
        },
        Err(NativeListIndexUnavailable::Expansion) => Selection::Generic,
        Err(NativeListIndexUnavailable::Geometry | NativeListIndexUnavailable::Encoding) => {
            Selection::Unknown
        }
    }
}

/// Select operands only; the caller must authenticate the actual compiler.
///
/// # Errors
/// Rejects missing original geometry, unresolved expansion and unknown native
/// immediate-index width.
pub fn compile_native_list_index(
    words: &NativeCompilerWords<'_>,
    operand_from: usize,
    version: TclVersion,
) -> Result<NativeListIndexInstruction, NativeListIndexUnavailable> {
    use NativeListIndexUnavailable as Unavailable;
    let projected =
        project_native_compiler_words(words, version).map_err(|_| Unavailable::Geometry)?;
    let arguments = projected.get(operand_from..).ok_or(Unavailable::Geometry)?;
    if operand_from == 0 || arguments.is_empty() {
        return Err(Unavailable::Geometry);
    }
    if arguments.iter().any(|word| word.shape == Shape::Expanded) {
        return Err(Unavailable::Expansion);
    }
    let immediate = if let [_, index] = arguments {
        if version == TclVersion::V8_5 && index.shape == Shape::BackslashLiteral {
            None
        } else {
            index
                .literal
                .as_deref()
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .map(|text| tcl_cmd_core::index::compiled_list_index_in(text, version))
                .transpose()
                .map_err(|_| Unavailable::Encoding)?
                .flatten()
        }
    } else {
        None
    };
    let (operation, count) = match immediate {
        Some(index) => (NativeListIndexOperation::Immediate(index), 1),
        None if arguments.len() == 2 => (NativeListIndexOperation::Single, 2),
        None => (
            NativeListIndexOperation::Multi(
                u32::try_from(arguments.len()).map_err(|_| Unavailable::Geometry)?,
            ),
            arguments.len(),
        ),
    };
    Ok(NativeListIndexInstruction {
        operands: arguments[..count]
            .iter()
            .map(|word| word.operand.clone())
            .collect(),
        operation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiled_index_follows_the_64_bit_host_and_malformed_runtime_operands() {
        // C9 on a 64-bit Tcl_Size: a range error evaluates the index object,
        // and `end+N` past one is after the end.
        for (spec, encoded) in [("2147483648", None), ("end+5", Some(-1))] {
            assert_eq!(
                tcl_cmd_core::index::compiled_list_index_in(spec, TclVersion::V9_0)
                    .unwrap()
                    .map(NativeCompiledListIndex::encoded),
                encoded,
                "{spec}"
            );
        }
        assert_eq!(
            tcl_cmd_core::index::compiled_list_index_in("bad", TclVersion::V9_0).unwrap(),
            None
        );
        for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
            assert_eq!(
                tcl_cmd_core::index::compiled_list_index_in("-1", version)
                    .unwrap()
                    .unwrap()
                    .encoded(),
                -1,
            );
            assert_eq!(
                tcl_cmd_core::index::compiled_list_index_in("end+1", version)
                    .unwrap()
                    .map(NativeCompiledListIndex::encoded),
                (version == TclVersion::V8_6).then_some(-1),
            );
            let end = tcl_cmd_core::index::compiled_list_index_in("end-1", version)
                .unwrap()
                .unwrap();
            assert_eq!(end.encoded(), -3);
            assert_eq!(end.resolve(3), Some(1));
            assert_eq!(end.resolve(0), None);
        }
    }
}
