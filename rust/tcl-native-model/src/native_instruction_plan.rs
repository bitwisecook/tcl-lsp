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

//! Portable original-word instruction recipes for admitted C compiler operations.
//!
//! The concrete producer must independently authenticate the selected command
//! token, compiler attachment and implementation prerequisites. This projection
//! does not grant that authority or create a local-variable table.

use crate::InvocationDialect;
use crate::native_compilation::NativeAppendKind;
use crate::native_compiler_words::NativeCompilerWords;

/// The compiler evaluates these original words without compiling the script body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeUplevelInstruction {
    /// Original explicit level word, or the native compiler's literal `1`.
    pub level_word: Option<usize>,
    /// Original script fragments, concatenated by the native stack instruction.
    pub script_words: std::ops::Range<usize>,
}

/// Concatenation prepares only original operands, never a generated script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeConcatInstruction {
    /// All original compiler operands have known bytes, including no operands.
    Literal {
        /// Exact output of the selected byte concatenation law.
        bytes: Vec<u8>,
        /// Actual native compiler construction route.
        allocation: NativeConcatLiteralAllocation,
    },
    /// Evaluate each original parser operand before the native stack operation.
    Operands(Vec<crate::native_compiler_word_projection::NativeCompilerWordOperand>),
}

/// A selected format compiler pushes these pieces in their exact lexical order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeFormatStringInstruction {
    /// Nonempty format fragments and each original value word, once.
    pub pieces: Vec<NativeFormatStringPiece>,
    /// Literal registration is release-specific even when bytes agree.
    pub literal_allocation: NativeFormatLiteralAllocation,
}

/// A format literal never substitutes; a value retains its original compiler word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeFormatStringPiece {
    /// Decoded nonempty ASCII format bytes, with `%%` replaced by `%`.
    Literal(Vec<u8>),
    /// Exact index in the complete original word vector, including its head.
    Value(usize),
}

/// Original C format compiler literal-header construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeFormatLiteralAllocation {
    /// C8.6/C9.0 register bytes in the native literal tables.
    Registered,
    /// C9.1 adds each fresh String object without local or global sharing.
    PrivateString,
}

/// Constant concatenation preserves the compiler's original object route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeConcatLiteralAllocation {
    /// Native registration from output bytes, including C9.1's no-argument form.
    Registered,
    /// C9.1 retains a fresh empty NULL-primary header without global registration.
    PrivateEmpty,
    /// C9.1 retains the original unknown-count String primary without registration.
    PrivateString,
}

/// One original operand or canonical compiler-selected replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeNamedInvocationWord {
    /// Evaluate the retained parser operand, including a literal expansion member.
    Original(crate::native_compiler_word_projection::NativeCompilerWordOperand),
    /// Register the selected canonical ensemble member without reparsing it.
    Replacement(Vec<u8>),
}

/// Pure stack/usage layout; its caller must retain the actual compiler selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeNamedInvocationInstruction {
    /// Actual original compiler visits preceding the selected named fallback.
    pub preparations: Vec<crate::native_control_compilation::NativeControlPreparationStep>,
    /// Name fixed at compilation, not an implementation selected after argv.
    pub name: Vec<u8>,
    /// Native direct invocation or original ensemble usage rewrite.
    pub protocol: crate::native_compilation::NativeNamedInvocationProtocol,
    /// Number of original post-head operands consumed by selection.
    pub arguments_from: usize,
    /// Ordered operands; Direct excludes the selected private head itself.
    pub words: Vec<NativeNamedInvocationWord>,
    /// Expansion flags aligned with `words`; literal parser expansions are false.
    pub expanded: Vec<bool>,
}

/// Original selection of an installed private named-invocation compiler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeNamedWorkerCompilation {
    /// The selected native compiler declines to the original public invocation.
    Generic,
    /// The selected worker's own compiler captures a direct named invocation.
    Named(NativeNamedInvocationInstruction),
    /// Its actual grammar or original operand geometry is unavailable.
    Unavailable,
}

/// Ordered original-word append operands. Indices include the command head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeAppendInstruction {
    /// String versus List physical mutation.
    pub kind: NativeAppendKind,
    /// Original value words, evaluated before the first variable operation.
    pub values: std::ops::Range<usize>,
    /// Actual compiler's single-object or argument-List instruction shape.
    pub operands: NativeAppendOperands,
}

impl NativeAppendInstruction {
    /// Whether this plan for a script outside a procedure body appends its one
    /// value as the procedure would, because the script is evaluated in a frame
    /// with local variables.
    #[must_use]
    pub fn appends_element_in_procedure_frame(&self, release: tcl_dialect::TclVersion) -> bool {
        release.evaluated_lappend_follows_procedure_frame()
            && self.values.len() == 1
            && matches!(
                self.operands,
                NativeAppendOperands::ListElements {
                    strip_single_expanded: false,
                    ..
                }
            )
    }
}

/// The selected append compiler's stack value recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeAppendOperands {
    /// Each String operand has a separate append/store/observer boundary.
    StringObjects,
    /// One procedure-frame List element, without an intermediate List header.
    ListElement,
    /// Build native expansion segments, then execute one List append.
    ListElements {
        /// Ordered Word/List/Concat steps; no flattened substituted argv.
        steps: Vec<NativeArgumentListStep>,
        /// One expanded operand uses the actual full-range List instruction.
        strip_single_expanded: bool,
    },
}

/// Native argument-List construction, shared by both concrete producers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeArgumentListStep {
    /// Evaluate one operand in the calling recipe's retained compiler vector.
    Word(usize),
    /// Construct a List from this many evaluated stack objects.
    List(usize),
    /// Concatenate the two genuine Lists on top of the operand stack.
    Concat,
}

/// Selected List-append instruction handling of an empty evaluated input.
/// This recipe does not authenticate an object or grant compiler admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeListAppendEmptyPublication {
    /// After validating an existing receiver, return it without copying/storing.
    pub skip_existing_store: bool,
    /// A missing receiver receives a fresh empty object instead of the input.
    pub fresh_missing_receiver: bool,
}

/// Project the actual native List-append instruction's empty-input branch.
/// C9.1 changes both branches; earlier instructions always publish the input
/// or the selected appended receiver, including for an empty input.
#[must_use]
pub fn native_list_append_empty_publication(
    protocol: tcl_syntax::native_string::NativeStringProtocol,
) -> Option<NativeListAppendEmptyPublication> {
    use tcl_dialect::TclVersion;
    use tcl_syntax::native_string::NativeStringProtocol;
    match protocol {
        NativeStringProtocol::C(version) if version >= TclVersion::V8_5 => {
            let changed = version == TclVersion::V9_1;
            Some(NativeListAppendEmptyPublication {
                skip_existing_store: changed,
                fresh_missing_receiver: changed,
            })
        }
        _ => None,
    }
}

/// The list-construction steps for the operands in `values`.
#[must_use]
pub fn argument_list_steps(
    words: &NativeCompilerWords<'_>,
    values: std::ops::Range<usize>,
    dialect: InvocationDialect,
) -> Vec<NativeArgumentListStep> {
    argument_list_steps_for_expansion(
        values.map(|index| (index, words.original_words()[index].group().expand)),
        dialect,
    )
}

/// The list-construction steps for operands, each flagged when expanded.
#[must_use]
pub fn argument_list_steps_for_expansion(
    words: impl IntoIterator<Item = (usize, bool)>,
    dialect: InvocationDialect,
) -> Vec<NativeArgumentListStep> {
    argument_list_steps_for_expansion_with_prefix(words, dialect, 0)
}

/// [`argument_list_steps_for_expansion`] after `prefix` already-pushed objects.
#[must_use]
pub fn argument_list_steps_for_expansion_with_prefix(
    words: impl IntoIterator<Item = (usize, bool)>,
    dialect: InvocationDialect,
    prefix: usize,
) -> Vec<NativeArgumentListStep> {
    use NativeArgumentListStep as Step;
    let limit =
        crate::native_compilation::NativeTailcallStack::argument_list_segment_limit(dialect);
    let mut steps = Vec::new();
    let mut pending = prefix;
    let mut concatenated = false;
    for (index, expanded) in words {
        if expanded && pending > 0 {
            steps.push(Step::List(pending));
            if concatenated {
                steps.push(Step::Concat);
            }
            pending = 0;
            concatenated = true;
        }
        steps.push(Step::Word(index));
        if expanded {
            if concatenated {
                steps.push(Step::Concat);
            }
            concatenated = true;
        } else {
            pending += 1;
            if limit.is_some_and(|limit| pending > limit) {
                steps.push(Step::List(pending));
                if concatenated {
                    steps.push(Step::Concat);
                }
                pending = 0;
                concatenated = true;
            }
        }
    }
    if pending > 0 {
        steps.push(Step::List(pending));
        if concatenated {
            steps.push(Step::Concat);
        }
    } else if !concatenated {
        steps.push(Step::List(0));
    }
    steps
}
