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

//! `foreach` — iterate over one or more lists.

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "foreach varlist1 list1 ?varlist2 list2 ...? body",
    ..FormSpec::DEFAULT
}];

/// Exact cardinality places the final body without reading iterator values.
fn foreach_count_arg_roles(count: usize) -> Vec<(u8, ArgRole)> {
    if count >= 3 {
        u8::try_from(count - 1).map_or_default(|last| vec![(last, ArgRole::Body)])
    } else {
        Vec::new()
    }
}
/// `foreach varlist1 list1 ?varlist2 list2 ...? body`: binder groups — the
/// stride and the excluded trailing body are `REPEATED`'s, which the group row
/// cites — then the body per iteration. At least one whole group is needed,
/// so the body is the last word once there are three.
pub const GRAMMAR: ClauseGrammarSpec = ClauseGrammarSpec {
    head: ClauseRow::EMPTY_HEAD,
    rows: &[ClauseRow::group(0, ClauseTiming::PerIteration)],
    tail: Some(ClauseRow::once(None, SCRIPT, ClauseTiming::PerIteration)),
    fallthrough_body: None,
    default_clause: None,
    selection: ClauseSelection::All,
    surface: None,
};
/// The body script.
const SCRIPT: &[ClauseSlot] = &[ClauseSlot::of(ArgRole::Body)];

/// Command spec for `foreach`.
/// `?varlist list?...` repeats before the trailing body: the variable specs
/// sit at every other argument from 0, and the body — the last word — is
/// excluded.  The clause grammar's group row cites this layout and marks the
/// body; this declares the repeating head so no consumer has to re-derive the
/// stride from the command's name.
static REPEATED: &[RepeatedArgLayout] = &[RepeatedArgLayout {
    exclude_trailing: 1,
    ..RepeatedArgLayout::strided(ArgRole::LoopVarList, 0, 2)
}];

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "foreach",
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::CONSERVATIVE
                .with_body_boundary(tcl_registry::completion::CompletionBoundary::LOOP),
        ),
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec::CALLER),
        successful_handler: Some(
            tcl_registry::native_compilation::SuccessfulHandlerSpec::PossibleBodies,
        ),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::Foreach,
            operation: tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::Foreach,
            ),
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("foreach"),
        surface: Some(SpecSurface::ALL_TCL_AND_IRULES),
        traits: Traits::NOT_PROC_FACTORY
            | Traits::BYTE_COMPILED
            | Traits::CONTROL_FLOW
            | Traits::LANGUAGE_KEYWORD
            | Traits::HAS_LOOP_BODY
            | Traits::NEVER_INLINE_BODY
            | Traits::LOOP_LIST_HEADER,
        // `varList list ?varList list ...? body` — an odd count from 3
        // (n varList/list pairs, n >= 1, + 1 body — confirmed against
        // tclsh 8.6.14: `foreach a $l1 b $l2 body extra` (6 args) fails
        // "wrong # args").
        arity: Arity::stepped(3, Arity::UNLIMITED, 2),
        representation_effect: Some(RepresentationEffect::CoerceOrdinaryListPairs {
            variables_from: 0,
        }),
        arg_role_count_resolver: Some(foreach_count_arg_roles),
        arg_role_resolver_roles: &[ArgRole::Body],
        clause_grammar: Some(&GRAMMAR),
        repeated_args: REPEATED,
        // Index 0 here is a fixed key, not a real source-position argument
        // index: the CFG builder lowers a `foreach` header to a synthetic
        // `Statement::Call` whose `args` are *only* the list arguments (one
        // per iterator group — the var-lists live in `defs`, not `args`; see
        // `cfg_builder::cfg_lower::lower_foreach`). Every list argument
        // expects the same List intrep (`$l` forces it via
        // `TclListObjGetElements`, exactly like `llength`'s operand), so
        // `shimmer::use_site::foreach_header_expected_type` reads this one
        // entry and applies it uniformly to every iterator group, including
        // the later ones a positional per-index table couldn't reach.
        arg_types: &[(
            0,
            ArgTypeHint {
                expected: Some(TclType::List),
                shimmers: true,
                transparent_from: &[],
            },
        )],
        lowering_hook: Some(tcl_registry::hooks::LoweringHookId::Foreach),
        return_type: Some(TclType::String),
        var_write_typing: VarWriteTyping::ElementsOf { container_arg: 0 },
        hover: Some(HoverSnippet {
            summary: "Iterate over one or more lists, assigning loop variables from each.",
            synopsis: &[
                "foreach varname list body",
                "foreach varlist1 list1 ?varlist2 list2 ...? body",
            ],
            snippet: "In the simple form, varname takes on each value of list in turn and body runs once per value. In the general form, each varlist/list pair is handled independently: on every iteration, the variables of each varlist are assigned consecutive values from its corresponding list, as if by lindex. Iteration continues until every value from every list has been used exactly once — enough passes to exhaust the longest list — and a list too short for its varlist supplies empty strings for the missing elements on later passes. break and continue inside body behave exactly as they do in for. foreach itself always returns an empty string, regardless of what body does.",
            source: "Tcl foreach(n)",
            examples: "foreach x {a b c} {\n    puts $x\n}\nforeach {name value} {height 6 width 8} {\n    puts \"$name = $value\"\n}\nforeach x {1 2 3} y {a b} {\n    puts \"$x $y\"\n}",
            return_value: "An empty string.",
        }),
        forms: FORMS,
        side_effects: tcl_registry::knowledge::Knowledge::declared(
            tcl_registry::iteration_entry::PAIRED_LOOP_LEGACY_EFFECTS,
        ),
        analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::Foreach),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::iteration::FOREACH,
        ),
        ..CommandSpec::DEFAULT
    }
}
