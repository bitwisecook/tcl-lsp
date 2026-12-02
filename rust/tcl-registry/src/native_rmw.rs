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

//! The registry side of the read/modify/write protocol: Increment's object
//! protocol from resolved invocation facts, and its compile-time amount
//! embedding. The protocol itself is [`tcl_native_model::native_rmw`].

pub use tcl_native_model::native_rmw::*;

/// Increment's immediate-amount compile decision over invocation arguments.
pub trait NativeIncrementAmountEmbedding {
    /// Whether the selected C compiler embeds this small literal amount in
    /// an immediate opcode. Its compile-time temporary String is independent
    /// of runtime operand objects; generic and substituted values decline.
    #[must_use]
    fn embeds_amount(
        self,
        arguments: crate::InvocationArguments<'_>,
        selection: crate::native_compilation::NativeCompilationSelection,
        original_shape: crate::native_compilation::NativeCompilationWordShape,
    ) -> bool;
}

impl NativeIncrementAmountEmbedding for NativeIncrementObjectProtocol {
    fn embeds_amount(
        self,
        arguments: crate::InvocationArguments<'_>,
        selection: crate::native_compilation::NativeCompilationSelection,
        original_shape: crate::native_compilation::NativeCompilationWordShape,
    ) -> bool {
        use crate::native_compilation::{
            NativeCompilationSelection as Selection, NativeCompilationWordShape as Shape,
        };
        if !matches!(
            selection,
            Selection::Inline {
                operation: crate::SemanticOperationId::StructuredLowering(
                    crate::hooks::LoweringHookId::Incr
                ),
                ..
            }
        ) || !matches!(
            original_shape,
            Shape::Literal | Shape::QuotedLiteral | Shape::BracedLiteral
        ) {
            return false;
        }
        let Some(dialect) = arguments.dialect() else {
            return false;
        };
        if dialect.native_scalar_getter_protocol() != Some(self.engine()) {
            return false;
        }
        let Some(version) = self.engine().tcl_version() else {
            return false;
        };
        let Some(amount) = self
            .amount_argument()
            .and_then(|argument| arguments.literal_at(argument))
        else {
            return false;
        };
        matches!(
            tcl_syntax::number::parse_whole_with(
                amount,
                tcl_syntax::number::ParseFlags::for_syntax(version.number_syntax()),
            ),
            Some(tcl_syntax::number::Number::Int(value)) if (-127..=127).contains(&value)
        )
    }
}

impl crate::InvocationFacts {
    /// Authored Increment object-hook obligations at the actual native axis.
    /// The caller must retain each original object at its reached conversion
    /// phase, after any selected read callbacks. No variable-name lookup or
    /// normal numeric result can close these original-input obligations.
    #[must_use]
    pub fn increment_object_protocol(
        &self,
        arguments: crate::InvocationArguments<'_>,
    ) -> Option<NativeIncrementObjectProtocol> {
        if self.native_result != Some(crate::native_result::NativeResultContract::IncrementStore)
            || self.operation
                != crate::SemanticOperationId::StructuredLowering(
                    crate::hooks::LoweringHookId::Incr,
                )
            || self.arity_accepts_frozen_arguments() != Some(true)
            || self.frozen_argument_count != arguments.exact_argv_len()
        {
            return None;
        }
        let count = arguments
            .exact_argv_len()?
            .checked_sub(self.argument_offset)?;
        if !matches!(count, 1 | 2) {
            return None;
        }
        arguments
            .dialect()?
            .native_increment_object_protocol((count == 2).then(|| self.argument_offset + 1))
    }
}
