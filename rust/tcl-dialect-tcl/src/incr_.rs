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

//! `incr` — increment a variable.

use tcl_dialect::model::SpecSurface;
use tcl_registry::forms::CommandForm;
use tcl_registry::hooks::{InlineCodegenHookId, LoweringHookId};
use tcl_registry::prelude::*;

const SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    target: SideEffectTarget::Variable,
    reads: true,
    writes: true,
    ..SideEffect::DEFAULT
}];

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "incr varName ?increment?",
    ..FormSpec::DEFAULT
}];

/// `incr varName` — implicit increment of 1.
const INCR_IMPLICIT: CommandForm = CommandForm {
    name: "implicit",
    arity: Arity::exact(1),
    arg_roles: &[(0, ArgRole::VarWrite)],
    lowering_hook: Some(LoweringHookId::Incr),
    ..CommandForm::DEFAULT
};

/// `incr varName increment` — explicit increment.
const INCR_EXPLICIT: CommandForm = CommandForm {
    name: "explicit",
    arity: Arity::exact(2),
    arg_roles: &[(0, ArgRole::VarWrite)],
    lowering_hook: Some(LoweringHookId::Incr),
    ..CommandForm::DEFAULT
};

/// Command spec for `incr`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "incr",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec::CALLER),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::Increment,
            operation: tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::Incr,
            ),
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::exact(&[
                tcl_registry::completion::CompletionCode::Ok,
                tcl_registry::completion::CompletionCode::Error,
            ]),
        ),
        runtime_backing: RuntimeBacking::shipped("incr"),
        surface: Some(SpecSurface::ALL_TCL_AND_IRULES),
        traits: Traits::FRAMELESS_RUNTIME
            | Traits::BYTE_COMPILED
            | Traits::READS_BEFORE_WRITE
            | Traits::FIRST_ARG_VARNAME,
        arity: Arity::new(1, 2),
        arg_roles: &[(0, ArgRole::VarWrite)],
        assigns_variable_at: Some(0),
        safe_on_uninit: Some(SpecSurface::TCL85_PLUS),
        return_type: Some(TclType::Int),
        arg_types: &[
            (
                0,
                ArgTypeHint {
                    expected: Some(TclType::Int),
                    shimmers: true,
                    transparent_from: &[],
                },
            ),
            (
                1,
                ArgTypeHint {
                    expected: Some(TclType::Int),
                    shimmers: true,
                    transparent_from: &[],
                },
            ),
        ],
        hover: Some(HoverSnippet {
            summary: "Increment the value of a variable",
            synopsis: &["incr varName ?increment?"],
            snippet: "Increments the value stored in the variable whose name is varName; the variable's current value must be an integer. If increment is given, its value (also an integer) is added to varName; otherwise 1 is added. The new value is stored as a decimal string in varName and also returned as the result. From Tcl 8.5 onward, varName may be unset: it is then initialised to increment (or the default of 1) instead of raising a \"no such variable\" error. From Tcl 9.0 onward, incrementing a non-existent element of an array that has a default value (see `array default`) stores the sum of that default and the increment, rather than just the increment (or 1). `incr x 0` is a common idiom for validating that x already holds an integer without changing it.",
            source: "Tcl incr(n)",
            examples: "set count 0\nincr count       ;# count is now 1\nincr count 41    ;# count is now 42\nincr count 0     ;# validates count is an integer without changing it\nincr total 5     ;# Tcl 8.5+: total is unset, so it's initialised to 5",
            return_value: "The variable's new value: an integer, stored as a decimal string.",
        }),
        lowering_hook: Some(LoweringHookId::Incr),
        native_lowering: Some(NativeLowering::CellReadModifyWrite(CellUpdate::Increment)),
        native_result: Some(tcl_registry::native_result::NativeResultContract::IncrementStore),
        inline_codegen_hook: Some(InlineCodegenHookId::Incr),
        command_forms: &[INCR_IMPLICIT, INCR_EXPLICIT],
        forms: FORMS,
        world_effects: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::WorldEffectDescriptor::VARIABLE_READ_MODIFY_WRITE,
        ),
        side_effects: tcl_registry::knowledge::Knowledge::declared(SIDE_EFFECTS),
        ..CommandSpec::DEFAULT
    }
}
