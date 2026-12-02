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

//! Native script compilation boundaries and operation selection before argv.
//!
//! These descriptors supplement runtime dispatch; a terminal runtime command
//! target cannot prove that an interpreter previously compiled an operation.

use crate::InvocationWords;
use tcl_dialect::TclVersion;
use tcl_dialect::model::Family;
use tcl_native_model::InvocationDialect;

pub use tcl_native_model::native_compilation::*;
pub use tcl_native_model::native_compiler_words::NativeCompilationWordShape;

mod compiled_bodies;
mod grammar_selection;
mod introspection_grammars;
mod name_effects;
mod original_word_selection;
mod string_grammars;
mod successful_handler;
mod variable_and_list_grammars;
mod word_selection;

pub use compiled_bodies::NativeCompiledBodySelection;
pub use name_effects::NativeCompilerNameEffectSelection;
pub use successful_handler::NativeSuccessfulHandlerSelection;
pub use word_selection::NativeWordSelection;

pub(crate) use grammar_selection::clock_reading_value;
pub use name_effects::NativeOriginalCompilerNameEffects;
#[cfg(test)]
use string_grammars::named_ensemble_grammar;
use string_grammars::regexp_compiler_pattern_index;
pub use string_grammars::{NamedCompilerOperandView, named_arity_at};
pub use successful_handler::{
    NormalHandlerImplementationLookup, NormalValueLeafProvider, PossibleBodyTopology,
    PossibleHandlerBodyFlow, SuccessfulHandlerEffects, SuccessfulHandlerSpec,
    UserProcedureInvocation, VariableOperandBindingPhase, VariableOutputLookup,
};
pub use tcl_native_model::native_compiler_words::splits_into_text_tokens;
pub use tcl_native_model::native_upvar_compilation::original_upvar_level_width;

/// Character-script trace callbacks enter the direct evaluator in the
/// triggering frame; they do not inherit the installer's compiler mode.
#[must_use]
pub const fn trace_callback_compilation(
    _protocol: tcl_native_model::native_variable_trace::NativeVariableTraceProtocol,
) -> NativeCompilationContext {
    // Source proof: naming.variable.trace-callback-direct-source (docs/design/analysis/name-resolution-proofs/trace-callback-direct-source.md).
    NativeCompilationContext {
        mode: NativeCompilationMode::Direct,
        frame: NativeCompilationFrame::ScriptCode,
        loop_depth: 0,
        catch_depth: Some(0),
    }
}

/// Operand layouts over a call's words and arguments.
pub trait NativeOperandSelection {
    /// Independently describe operand layout for a proved compiler registration.
    /// Consumers retain its actual target, registration and guard prerequisites;
    /// the returned layout cannot turn an unresolved operation into an opcode.
    #[must_use]
    fn operand_layout(
        self,
        words: InvocationWords<'_>,
        shapes: &[NativeCompilationWordShape],
        dialect: Option<InvocationDialect>,
        context: NativeCompilationContext,
    ) -> Option<NativeCompilationOperandLayout>;
    /// Known original argv accepted by C9.1's frame-evaluation compiler.
    /// Frame existence is checked during execution, independently of this layout.
    #[must_use]
    fn uplevel_operands(
        self,
        arguments: crate::InvocationArguments<'_>,
    ) -> Option<NativeUplevelOperands>;
}

impl NativeOperandSelection for NativeCompilationSpec {
    fn operand_layout(
        self,
        words: InvocationWords<'_>,
        shapes: &[NativeCompilationWordShape],
        dialect: Option<InvocationDialect>,
        context: NativeCompilationContext,
    ) -> Option<NativeCompilationOperandLayout> {
        let dialect = dialect.filter(|dialect| dialect.family() == Some(Family::Tcl))?;
        if self.grammar != NativeCompilationGrammar::Regexp
            || dialect.tcl_version? < TclVersion::V8_5
            || context.mode != NativeCompilationMode::BytecodeObject
            || context.frame == NativeCompilationFrame::Unknown
            || words.arguments().exact_argv_len() != Some(shapes.len())
            || shapes.contains(&NativeCompilationWordShape::Expanded)
        {
            return None;
        }
        Some(NativeCompilationOperandLayout::Pattern {
            argument_index: regexp_compiler_pattern_index(words, shapes).ok()?,
            guard: NativeCompilationGuard::BeforeArguments,
        })
    }
    fn uplevel_operands(
        self,
        arguments: crate::InvocationArguments<'_>,
    ) -> Option<NativeUplevelOperands> {
        if self.grammar != NativeCompilationGrammar::Uplevel {
            return None;
        }
        let count = arguments.exact_argv_len()?;
        if !(1..=255).contains(&count) || arguments.literal_at(0).is_none() {
            return None;
        }
        let crate::frame_effect::FrameArgumentResolution::Valid {
            level_word_len,
            level,
        } = crate::FrameEffectSpec::UPLEVEL.resolve_arguments(arguments)
        else {
            return None;
        };
        match level {
            crate::FrameLevel::Relative(number) | crate::FrameLevel::Absolute(number)
                if number > i32::MAX as u32 =>
            {
                return None;
            }
            crate::FrameLevel::Dynamic => return None,
            _ => {}
        }
        Some(NativeUplevelOperands {
            level: (level_word_len == 1).then_some(0),
            script_from: level_word_len,
        })
    }
}

fn static_value_shape(shape: NativeCompilationWordShape) -> bool {
    literal_shape(shape) || shape == NativeCompilationWordShape::BackslashLiteral
}

fn literal_shape(shape: NativeCompilationWordShape) -> bool {
    matches!(
        shape,
        NativeCompilationWordShape::Literal
            | NativeCompilationWordShape::QuotedLiteral
            | NativeCompilationWordShape::BracedLiteral
    )
}

#[cfg(test)]
mod tailcall_tests;

#[cfg(test)]
mod simple_word_split_tests;

#[cfg(test)]
mod clock_reading_compiler_tests;

#[cfg(test)]
mod compiler_words_tests;
