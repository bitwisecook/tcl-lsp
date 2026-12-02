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

//! `for` — C-style loop with init, test, and next scripts.

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

const SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    reads: true,
    writes: true,
    ..SideEffect::DEFAULT
}];

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "for start test next body",
    ..FormSpec::DEFAULT
}];

/// One script word: `start`, `next` and `body`.
const SCRIPT: &[ClauseSlot] = &[ClauseSlot::of(ArgRole::Body)];
/// The `test` condition.
const TEST: &[ClauseSlot] = &[ClauseSlot::of(ArgRole::Expr)];

/// `for start test next body`: four positional clauses — `start` once before
/// the first test, the test before every iteration, `next` between
/// iterations, and the body per iteration.
pub const GRAMMAR: ClauseGrammarSpec = ClauseGrammarSpec {
    head: ClauseRow::head(SCRIPT, ClauseTiming::LoopFixture(LoopPhase::Init)),
    rows: &[
        ClauseRow::once(None, TEST, ClauseTiming::Selected),
        ClauseRow::once(None, SCRIPT, ClauseTiming::LoopFixture(LoopPhase::Next)),
    ],
    tail: Some(ClauseRow::once(None, SCRIPT, ClauseTiming::PerIteration)),
    fallthrough_body: None,
    default_clause: None,
    selection: ClauseSelection::All,
    surface: None,
};

/// Command spec for `for`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "for",
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::CONSERVATIVE
                .with_body_boundary(tcl_registry::completion::CompletionBoundary::LOOP),
        ),
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec::CALLER),
        successful_handler: Some(
            tcl_registry::native_compilation::SuccessfulHandlerSpec::PossibleBodies,
        ),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::ForLoop,
            operation: tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::For,
            ),
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("for"),
        surface: Some(SpecSurface::ALL_TCL_AND_IRULES),
        traits: Traits::NOT_PROC_FACTORY
            | Traits::BYTE_COMPILED
            | Traits::CONTROL_FLOW
            | Traits::LANGUAGE_KEYWORD
            | Traits::HAS_BOOLEAN_COND
            | Traits::HAS_LOOP_BODY
            | Traits::NEVER_INLINE_BODY,
        arity: Arity::exact(4),
        arg_roles: &[
            (0, ArgRole::Body),
            (1, ArgRole::Expr),
            (2, ArgRole::Body),
            (3, ArgRole::Body),
        ],
        clause_grammar: Some(&GRAMMAR),
        // `start` and `next` are genuine Tcl scripts — the semantic role above
        // is correct and every analysis consumer must keep walking them — but
        // a formatter keeps them on the `for` header line, expanding only the
        // trailing `body`.  Declaring the preference here is what lets the
        // formatting engine drop its `name == "for"` branch.
        arg_presentation: &[
            (0, ArgPresentation::InlineScript),
            (2, ArgPresentation::InlineScript),
        ],
        lowering_hook: Some(tcl_registry::hooks::LoweringHookId::For),
        native_lowering: Some(NativeLowering::Structured(
            tcl_registry::hooks::LoweringHookId::For,
        )),
        return_type: Some(TclType::String),
        arg_types: &[(
            1,
            ArgTypeHint {
                expected: Some(TclType::Boolean),
                shimmers: true,
                transparent_from: &[],
            },
        )],
        hover: Some(HoverSnippet {
            summary: "C-style loop with init, test, and next scripts.",
            synopsis: &["for start test next body"],
            snippet: "`start` (a Tcl script) runs once before the loop begins. Before each pass, `test` is evaluated as an expression; the loop continues while it is non-zero. After `body` runs, `next` runs, then `test` is re-evaluated. `continue` inside `body` skips the rest of that pass and jumps straight to `next` and the next `test` check; `break` inside `body` or `next` ends the loop immediately. Either way `for` itself returns an empty string. `test` should almost always be written in braces (e.g. `{$i < 10}`): an unbraced `test` is substituted once, before the loop starts, so it never sees changes `next` or `body` make and typically runs forever.",
            source: "Tcl for(n)",
            examples: "for {set i 0} {$i < 10} {incr i} {\n    puts $i\n}",
            return_value: "An empty string.",
        }),
        forms: FORMS,
        side_effects: tcl_registry::knowledge::Knowledge::declared(SIDE_EFFECTS),
        semantics: SemanticsDeclaration::Declared(&tcl_registry::value_transfer::iteration::FOR),
        ..CommandSpec::DEFAULT
    }
}
