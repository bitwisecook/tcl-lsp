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

//! `const` — define a constant variable (Tcl 9.0+, TIP 677).
//
// `const(n)` exists in the Tcl 9.0 and 9.1 TclCmd manual trees (identical
// DESCRIPTION/EXAMPLES/SEE ALSO/KEYWORDS text in both — TIP 677 landed in 9.0
// and picked up no delta in 9.1) and 404s in the 8.4, 8.5, and 8.6 trees —
// the command genuinely does not exist before 9.0.

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "const varName value",
    ..FormSpec::DEFAULT
}];

/// Command spec for `const`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "const",
        // tclsh 8.4 to 9.1: finishes normally or raises an error.
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::NORMAL_OR_ERROR,
        ),
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec::CALLER),
        // Native compileProc registration: pinned C Tcl 8.4.20–9.1.0 tclBasic.c.
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            // TclCompileConstCmd (tclCompCmds.c, 9.0.4/9.1.0): constImm/constStk.
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::Constant,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("const"),
        // Gated `TCL90_PLUS`: `const` does not exist in iRules' embedded Tcl
        // 8.4.6, so it is correctly neither pre-9.0 nor iRules-visible. See
        // `tcl9_commands_gated_to_tcl90` in registry.rs.
        surface: Some(SpecSurface::TCL90_PLUS),
        traits: Traits::BYTE_COMPILED
            | Traits::LANGUAGE_KEYWORD
            | Traits::FIRST_ARG_VARNAME
            | Traits::UNCONDITIONAL_VARIABLE_WRITE,
        arity: Arity::new(2, 2),
        assigns_variable_at: Some(0),
        arg_roles: &[(0, ArgRole::VarWrite)],
        semantics: SemanticsDeclaration::Declared(&crate::value_transfer::cell_write::CONST_WRITE),
        return_type: Some(TclType::String),
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::Variable,
            writes: true,
            ..SideEffect::DEFAULT
        }]),
        world_effects: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::WorldEffectDescriptor {
                composition: tcl_registry::world_effect::WorldEffectComposition::Replace,
                ..tcl_registry::WorldEffectDescriptor::VARIABLE_WRITE
            },
        ),
        hover: Some(HoverSnippet {
            summary: "Create and initialize an unmodifiable constant variable.",
            synopsis: &["const varName value"],
            snippet: "Normally used inside a procedure, method, or lambda body to create a constant local to that call, or inside a namespace eval body to create a constant in that namespace. varName is created (if it does not already exist) and initializes to value. Later writes and unsets fail. The Tcl 9 manual specifies an unqualified name. Tcl 9.0.4 and 9.1.0 also accept qualified names in an existing namespace. Arrays and array elements are rejected, as is a defined mutable scalar. Redeclaring a constant leaves its value in place, including in a loop. A constant is normally removed when its procedure returns or its namespace is deleted. Added in Tcl 9.0 (TIP 677).",
            source: "Tcl const(n)",
            examples: "proc circleArea {radius} {\n    const PI 3.14159\n    return [expr {$PI * $radius**2}]\n}\n\nnamespace eval ::acme {\n    const VERSION 3\n}\n\n# Safe to redeclare on every iteration of a loop:\nfor {set i 0} {$i < 3} {incr i} {\n    const STEP 1\n}",
            return_value: "The empty string on success. Errors if varName names a defined mutable scalar, an array or an array element, or its namespace cannot be resolved.",
        }),
        forms: FORMS,
        ..CommandSpec::DEFAULT
    }
}
