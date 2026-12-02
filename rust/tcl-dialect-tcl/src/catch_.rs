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

//! `catch` — evaluate script and trap exceptional returns.

use tcl_dialect::model::Family;
use tcl_dialect::model::SpecSurface;
use tcl_dialect::surface;
use tcl_registry::arity::ArityWindow;
use tcl_registry::lifecycle::Lifecycle;
use tcl_registry::prelude::*;

const SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    reads: true,
    writes: true,
    ..SideEffect::DEFAULT
}];

const FORMS: &[FormSpec] = &[
    FormSpec {
        synopsis: "catch script ?resultVarName? ?optionsVarName?",
        // `optionsVarName` (and the return-options dict it receives) was
        // added to the synopsis in Tcl 8.5's catch(n); 8.4's synopsis is
        // the narrower two-argument form below. `TCL85_PLUS` — not
        // extended to iRules — mirrors `incr_.rs`'s `safe_on_uninit:
        // Some(SpecSurface::TCL85_PLUS)`: iRules embeds a genuine Tcl 8.4.6
        // runtime with nothing backported at any BIG-IP version
        // (docs/design/compiler/dialects-events.md, "Dialect base
        // versions", ratified D3), so version-dependent behaviour follows
        // 8.4 there too.
        surface: Some(SpecSurface::TCL85_PLUS),
        ..FormSpec::DEFAULT
    },
    // Tcl 8.4's `catch(n)`: `catch script ?varName?` — a single result
    // variable (there named `varName`, not `resultVarName`) and no
    // `optionsVarName` / return-options dict. iRules' `catch` runs on that
    // same embedded 8.4.6 core (see the comment above), so it follows this
    // shape too.
    FormSpec {
        synopsis: "catch script ?varName?",
        surface: Some(surface![
            SpecSurface::core_in(Family::Tcl, &[("8.4", Some("8.5"))]),
            SpecSurface::core(Family::F5Irules)
        ]),
        ..FormSpec::DEFAULT
    },
];

/// Tcl 8.4's `catch` takes the result variable alone (`TclCompileCatchCmd`
/// and `Tcl_CatchObjCmd` raise `wrong # args` for a third word); the options
/// variable arrives in 8.5.
const ARITY_WINDOWS: &[ArityWindow] = &[
    ArityWindow {
        lifecycle: Lifecycle::UNSPECIFIED.retired_from("8.5"),
        arity: Arity::new(1, 2),
    },
    ArityWindow {
        lifecycle: Lifecycle::introduced_in("8.5"),
        arity: Arity::new(1, 3),
    },
];

/// The protected script.
const SCRIPT: &[ClauseSlot] = &[ClauseSlot::of(ArgRole::Body)];
/// `?resultVarName? ?optionsVarName?`. The names are bound whatever the
/// script's completion, and `catch`'s own `arg_roles` carries their
/// `VarWrite`; here they are the clause's binding words.
const RESULT_WORDS: &[ClauseSlot] = &[
    ClauseSlot::of(ArgRole::LoopVarList).optional(),
    ClauseSlot::of(ArgRole::LoopVarList).optional(),
];

/// `catch script ?resultVarName? ?optionsVarName?`: a protected script whose
/// completion is observed, and the words that receive it.
pub const GRAMMAR: ClauseGrammarSpec = ClauseGrammarSpec {
    head: ClauseRow::head(SCRIPT, ClauseTiming::Protected),
    rows: &[],
    tail: Some(ClauseRow::once(None, RESULT_WORDS, ClauseTiming::Selected)),
    fallthrough_body: None,
    default_clause: None,
    selection: ClauseSelection::All,
    surface: None,
};

/// Command spec for `catch`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "catch",
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::CONSERVATIVE
                .with_body_boundary(tcl_registry::completion::CompletionBoundary::CATCH),
        ),
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec::CALLER),
        successful_handler: Some(
            tcl_registry::native_compilation::SuccessfulHandlerSpec::CatchOutputs,
        ),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::Catch,
            operation: tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::Catch,
            ),
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("catch"),
        surface: Some(SpecSurface::ALL_TCL_AND_IRULES),
        traits: Traits::NOT_PROC_FACTORY
            | Traits::BYTE_COMPILED
            | Traits::CONTROL_FLOW
            | Traits::LANGUAGE_KEYWORD
            | Traits::UNCONDITIONAL_VARIABLE_WRITE,
        arity: Arity::new(1, 3),
        arity_windows: ARITY_WINDOWS,
        arg_roles: &[
            (0, ArgRole::Body),
            (1, ArgRole::VarWrite),
            (2, ArgRole::VarWrite),
        ],
        clause_grammar: Some(&GRAMMAR),
        lowering_hook: Some(tcl_registry::hooks::LoweringHookId::Catch),
        inline_codegen_hook: Some(tcl_registry::hooks::InlineCodegenHookId::Catch),
        return_type: Some(TclType::Int),
        // The result variable holds what the script returned and the options
        // variable a dictionary: neither is the integer completion code
        // `catch` itself returns.
        var_write_typing: VarWriteTyping::Destructured,
        hover: Some(HoverSnippet {
            summary: "Evaluate script and trap exceptional returns",
            synopsis: &["catch script ?resultVarName? ?optionsVarName?"],
            snippet: "Evaluates script in the caller's own variable scope and always completes normally, even when script raises an error — a single unguarded error never aborts the surrounding script. The integer catch returns is script's completion code: 0 (TCL_OK) for normal completion, 1 (TCL_ERROR) for an error, 2 (TCL_RETURN) if script executed return, 3 (TCL_BREAK) for break, 4 (TCL_CONTINUE) for continue, or a larger custom code set via `return -code`. When resultVarName is given, it is set to script's result on success or to the error message on failure. From Tcl 8.5, an optional third word, optionsVarName, receives a dict of the return options: -code and -level are always present, and on an error -errorinfo, -errorcode, and -errorline are added too — joined by -errorstack from Tcl 8.6 onward. Tcl 8.4's catch takes only the single result variable (there named varName) and has no options dict; iRules' embedded Tcl 8.4.6 runtime follows that same two-argument form. Only run-time errors are trapped: a syntax error Tcl finds while compiling script itself (e.g. unmatched braces) is not caught.",
            source: "Tcl man page catch.n",
            examples: "if {[catch {open $someFile w} fid]} {\n    puts stderr \"Could not open $someFile for writing\\n$fid\"\n    exit 1\n}\nif {[catch {expr {1 / 0}} result options]} {\n    puts \"error: $result (code [dict get $options -code])\"\n}",
            return_value: "An integer completion code — 0 (TCL_OK) through 4 (TCL_CONTINUE) for the standard completion codes, or a larger custom code set via `return -code`.",
        }),
        forms: FORMS,
        side_effects: tcl_registry::knowledge::Knowledge::declared(SIDE_EFFECTS),
        analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::Catch),
        semantics: SemanticsDeclaration::Declared(&tcl_registry::value_transfer::completion::CATCH),
        ..CommandSpec::DEFAULT
    }
}

/// Original C Tcl and F5 completion envelope, before return-options capture.
pub fn legacy_spec() -> CommandSpec {
    CommandSpec {
        surface: Some(surface![
            SpecSurface::core_in(Family::Tcl, &[("8.4", Some("8.5"))]),
            SpecSurface::core(Family::F5Irules)
        ]),
        arity: Arity::new(1, 2),
        arg_roles: &[(0, ArgRole::Body), (1, ArgRole::VarWrite)],
        ..spec()
    }
}

fn jim_roles(arguments: &[&str]) -> Vec<(u8, ArgRole)> {
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    let tcl_registry::catch_invocation::CatchInvocationSelection::Valid(selected) =
        tcl_registry::catch_invocation::select_catch_invocation(
            tcl_registry::InvocationArguments::literals(arguments),
            dialect,
        )
    else {
        return Vec::new();
    };
    let mut roles = Vec::new();
    if let Ok(index) = u8::try_from(selected.script_at) {
        roles.push((index, ArgRole::Body));
    }
    for index in [selected.result_var_at, selected.options_var_at]
        .into_iter()
        .flatten()
    {
        if let Ok(index) = u8::try_from(index) {
            roles.push((index, ArgRole::VarWrite));
        }
    }
    roles
}

/// Jim's one form; the C Tcl forms belong to releases this row never reaches.
const JIM_FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "catch ?-?no?code ...? ?--? script ?resultVarName? ?optionsVarName?",
    surface: Some(surface![SpecSurface::core_in(
        Family::Jim,
        &[("0.84", None)]
    )]),
    ..FormSpec::DEFAULT
}];

/// Jim's completion-switch grammar and positional capture variables.
pub fn jim_spec() -> CommandSpec {
    CommandSpec {
        surface: Some(surface![SpecSurface::core_in(
            Family::Jim,
            &[("0.84", None)]
        )]),
        forms: JIM_FORMS,
        arity: Arity::at_least(1),
        arg_roles: &[],
        arg_role_resolver: Some(jim_roles),
        arg_role_resolver_roles: &[ArgRole::Body, ArgRole::VarWrite],
        inline_codegen_hook: None,
        ..spec()
    }
}
