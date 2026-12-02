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

//! Native list-object callback obligations, separate from object mutation.

use crate::native_compilation::{NativeCompilationSelection, SuccessfulHandlerSpec};
use crate::{IntrinsicId, InvocationArguments, InvocationFacts, SemanticOperationId};

/// Native object method whose interpreter-world effects need independent proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeListMethod {
    /// Materialize an index or variable name, possibly through nested strings.
    StringAccess,
    /// Duplicate the object's internal representation.
    Duplicate,
    /// Read the object's length.
    Length,
    /// Select an indexed element.
    Index,
    /// Select a range, potentially changing the receiver's representation/cache.
    Slice,
    /// Materialize an element array, potentially changing the receiver's cache.
    Elements,
}

/// A possible method dispatch on one original frozen argv object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NativeListMethodRequirement {
    /// Absolute post-head argv position, retaining member and alias offsets.
    pub argument: usize,
    /// Native method whose interpreter-world effects remain an obligation.
    pub method: NativeListMethod,
}

/// Ordered conservative runtime object-method obligations of a selected native invocation.
/// This grants no completion, result, compiler admission or representation proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeListObjectProtocol {
    /// The selected operation does not access or convert its input object.
    Ordinary,
    /// A stock list conversion can invoke custom string or intrep hooks.
    Conversion {
        /// Conservative original-operand conversion footprint.
        requirements: Vec<NativeListMethodRequirement>,
        /// A grouped index, nested element or preparation route remains unbounded.
        unresolved: bool,
    },
    /// Tcl 9 may invoke native methods on the captured original operands.
    Abstract {
        /// Conservative original-operand method footprint in preparation order.
        /// Alternative native branches need not invoke every listed method.
        requirements: Vec<NativeListMethodRequirement>,
        /// A grouped index, nested element or preparation route remains unbounded.
        unresolved: bool,
    },
    /// Actual engine, argv cardinality or native preparation is unproved.
    Unknown,
}

impl InvocationFacts {
    /// Runtime object-method obligations under the retained compiler selection.
    /// The caller separately proves actual handler identity and current objects;
    /// method closure says nothing about receiver/cache representation changes.
    /// Numeric index positions require independent current object-class proof;
    /// they supply neither contents, index validity nor a conversion guarantee.
    #[must_use]
    pub fn native_list_method_requirements(
        &self,
        arguments: InvocationArguments<'_>,
        selection: NativeCompilationSelection,
        proved_native_numeric_indices: &[usize],
    ) -> Option<NativeListObjectProtocol> {
        use crate::hooks::LoweringHookId;
        let iteration = matches!(
            self.operation,
            SemanticOperationId::StructuredLowering(LoweringHookId::Foreach | LoweringHookId::Lmap)
        );
        let leaf = matches!(
            self.operation,
            SemanticOperationId::Intrinsic(
                IntrinsicId::ListLength | IntrinsicId::ListIndex | IntrinsicId::ListRange
            )
        );
        if (!iteration && !leaf)
            || self.successful_handler
                != Some(if iteration {
                    SuccessfulHandlerSpec::PossibleBodies
                } else {
                    SuccessfulHandlerSpec::Leaf
                })
        {
            return None;
        }
        if self.arity_accepts_frozen_arguments() != Some(true)
            || self.frozen_argument_count != arguments.exact_argv_len()
        {
            return Some(NativeListObjectProtocol::Unknown);
        }
        let Some(abstract_dispatch) = abstract_list_dispatch(arguments.dialect()) else {
            return Some(NativeListObjectProtocol::Unknown);
        };
        let protocol =
            selected_requirements(self, arguments, selection, proved_native_numeric_indices)?;
        Some(match protocol {
            NativeListObjectProtocol::Abstract {
                requirements,
                unresolved,
            } if !abstract_dispatch => NativeListObjectProtocol::Conversion {
                requirements,
                unresolved,
            },
            protocol => protocol,
        })
    }
}

fn abstract_list_dispatch(dialect: Option<tcl_native_model::InvocationDialect>) -> Option<bool> {
    use tcl_dialect::{
        TclVersion,
        model::{Family, Release},
    };
    let dialect = dialect?;
    match (dialect.family(), dialect.tcl_version) {
        (Some(Family::Tcl), Some(version)) => Some(version >= TclVersion::V9_0),
        (Some(Family::Jim), _)
            if dialect
                .core_point
                .is_some_and(|point| point.release() == Release::JIM_0_84) =>
        {
            Some(false)
        }
        _ => None,
    }
}

fn selected_requirements(
    facts: &InvocationFacts,
    arguments: InvocationArguments<'_>,
    selection: NativeCompilationSelection,
    proved_native_numeric_indices: &[usize],
) -> Option<NativeListObjectProtocol> {
    use NativeListMethod::{Duplicate, Elements, Index, Length, Slice, StringAccess};

    let dialect = arguments.dialect()?;
    let iteration = matches!(
        facts.operation,
        SemanticOperationId::StructuredLowering(
            crate::hooks::LoweringHookId::Foreach | crate::hooks::LoweringHookId::Lmap
        )
    );
    let count = arguments
        .exact_argv_len()?
        .checked_sub(facts.argument_offset)?;
    let mut requirements = Vec::new();
    let mut unresolved = false;
    let operand = facts.argument_offset;
    let mut add = |argument, methods: &[NativeListMethod]| {
        requirements.extend(
            methods
                .iter()
                .map(|&method| NativeListMethodRequirement { argument, method }),
        );
    };
    match facts.operation {
        SemanticOperationId::Intrinsic(IntrinsicId::ListLength) if count == 1 => {
            add(operand, &[Length]);
        }
        SemanticOperationId::Intrinsic(IntrinsicId::ListRange) if count == 3 => {
            for index in operand + 1..operand + 3 {
                if !proved_native_numeric_indices.contains(&index) {
                    add(index, &[StringAccess]);
                }
            }
            add(operand, &[Length, Slice]);
            if !matches!(selection, NativeCompilationSelection::Generic) {
                add(operand, &[Elements]);
            }
        }
        SemanticOperationId::Intrinsic(IntrinsicId::ListIndex) if count >= 1 => {
            if count == 1 {
                return Some(NativeListObjectProtocol::Ordinary);
            }
            for index in operand + 1..operand + count {
                if !proved_native_numeric_indices.contains(&index) {
                    add(index, &[StringAccess]);
                }
            }
            if count == 2 {
                let scalar = proved_native_numeric_indices.contains(&(operand + 1))
                    || arguments.literal_at(operand + 1).is_some_and(|text| {
                        dialect.index_syntax().is_some_and(|syntax| {
                            tcl_cmd_core::index::resolve_opt_in(text, 1, syntax).is_some()
                        })
                    });
                if !scalar {
                    add(operand + 1, &[Duplicate, Elements]);
                    unresolved = arguments
                        .literal_at(operand + 1)
                        .and_then(|text| {
                            tcl_syntax::list::split_list_bytes_in(
                                text.as_bytes(),
                                dialect.word_values.list,
                                dialect.lexer_grammar.escapes,
                            )
                            .ok()
                        })
                        .is_none_or(|elements| elements.len() > 1);
                }
            } else {
                unresolved = true;
            }
            add(operand, &[Length, Index]);
            if !matches!(selection, NativeCompilationSelection::Generic) {
                add(operand, &[Elements]);
            }
        }
        _ if iteration && count >= 3 && count % 2 == 1 => {
            let compiled = matches!(selection, NativeCompilationSelection::Inline {
                    operation, .. } if operation == facts.operation);
            if !compiled && !matches!(selection, NativeCompilationSelection::Generic) {
                unresolved = true;
            }
            for variable in (operand..operand + count - 1).step_by(2) {
                if !compiled {
                    add(variable, &[Duplicate, Length, Elements, StringAccess]);
                }
                add(variable + 1, &[Duplicate, Length, Index, Elements]);
            }
        }
        _ => return Some(NativeListObjectProtocol::Unknown),
    }
    Some(NativeListObjectProtocol::Abstract {
        requirements,
        unresolved,
    })
}
