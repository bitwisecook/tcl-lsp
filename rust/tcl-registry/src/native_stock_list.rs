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

//! The registry side of stock list length: the length protocol selected from
//! resolved invocation facts, and its completion route. The protocol itself
//! is [`tcl_native_model::native_stock_list`].

pub use tcl_native_model::native_stock_list::*;

use crate::native_compilation::{NativeCompilationSelection, SuccessfulHandlerSpec};
use crate::native_result::{NativeListMethodProvider, NativeResultContract};
use crate::{IntrinsicId, InvocationArguments, InvocationFacts, SemanticOperationId};

/// The completion route of a stock list length.
pub trait NativeStockListCompletion {
    /// Bound completion after independently sealed conversion hooks. Observers
    /// and arbitrary original objects cannot borrow this OK/Error envelope.
    #[must_use]
    fn completion(self) -> crate::completion_route::InvocationCompletionRoute;
}

impl NativeStockListCompletion for NativeStockListLengthProtocol {
    fn completion(self) -> crate::completion_route::InvocationCompletionRoute {
        use crate::completion::CompletionCode::{Error, Ok};
        crate::completion_route::InvocationCompletionRoute::TclAlternatives(&[Ok, Error])
    }
}

impl InvocationFacts {
    /// Authored Length handler only; stock object/class and normal continuation
    /// must be proved at ingress. Generic representation metadata grants nothing.
    #[must_use]
    pub fn stock_list_length_protocol(
        &self,
        arguments: InvocationArguments<'_>,
    ) -> Option<NativeStockListLengthProtocol> {
        if self.operation != SemanticOperationId::Intrinsic(IntrinsicId::ListLength)
            || self.native_result != Some(NativeResultContract::ListLength)
            || self.successful_handler != Some(SuccessfulHandlerSpec::Leaf)
            || self.arity_accepts_frozen_arguments() != Some(true)
            || self.frozen_argument_count != arguments.exact_argv_len()
            || self.argument_offset.checked_add(1) != arguments.exact_argv_len()
        {
            return None;
        }
        Some(NativeStockListLengthProtocol::new(
            self.argument_offset,
            arguments.dialect()?.native_object_length_protocol()?,
        ))
    }

    /// Root-method effects of the native zero-argument generic list result.
    /// Compiled pooled objects decline: prior cache/class history is independent.
    /// This grants neither List representation nor allocation freshness.
    #[must_use]
    pub fn normal_empty_list_root_provider(
        &self,
        arguments: InvocationArguments<'_>,
        selection: NativeCompilationSelection,
    ) -> Option<NativeListMethodProvider> {
        if selection != NativeCompilationSelection::Generic
            || self.native_result != Some(NativeResultContract::ListArguments { from: 0 })
            || self.successful_handler != Some(SuccessfulHandlerSpec::Leaf)
            || self.arity_accepts_frozen_arguments() != Some(true)
            || self.frozen_argument_count != arguments.exact_argv_len()
            || arguments.exact_argv_len() != Some(self.argument_offset)
        {
            return None;
        }
        arguments.dialect()?.native_object_length_protocol()?;
        Some(NativeListMethodProvider::EmptyListRoot)
    }
}
