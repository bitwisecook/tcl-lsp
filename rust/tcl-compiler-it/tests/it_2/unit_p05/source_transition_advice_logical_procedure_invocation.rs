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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/logical_procedure_invocation.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::AnalysisResult;

use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::registry_invocation::source_structure::source_logical_procedure_call_at;

fn analyse(source: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}
#[test]
fn logical_calls_keep_actual_prior_definition_alias_prefix_move_and_replacement() {
    crate::install_surfaces();
    let source = "proc join {first second} {}\ninterp alias {} joined {} join captured\njoined value\nrename join archived\nproc join {new} {}\narchived alpha beta\njoin one\n";
    let analysis = analyse(source);
    let alias = source_logical_procedure_call_at(
        source,
        &analysis,
        u32::try_from(source.find("joined value").unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(alias.captured_argument_count(), 1);
    assert_eq!(
        alias
            .declaration(&analysis)
            .unwrap()
            .original_source_formals()
            .unwrap()
            .len(),
        2
    );
    for (needle, count) in [("archived alpha", 2), ("join one", 1)] {
        let call = source_logical_procedure_call_at(
            source,
            &analysis,
            u32::try_from(source.find(needle).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            call.declaration(&analysis)
                .unwrap()
                .original_source_formals()
                .unwrap()
                .len(),
            count
        );
    }
    let mut reports = analysis.clone();
    reports.all_procs.clear();
    assert_eq!(
        alias
            .declaration(&reports)
            .unwrap()
            .original_source_formals()
            .unwrap()
            .len(),
        2
    );
}
#[test]
fn logical_call_selection_retains_unknown_debt_and_refuses_deleted_or_dynamic_heads() {
    crate::install_surfaces();
    let source = "proc helper {value} {}\nmystery\nhelper $value\nrename helper {}\nhelper ignored\n$head data\n";
    let analysis = analyse(source);
    let call = source_logical_procedure_call_at(
        source,
        &analysis,
        u32::try_from(source.find("helper $value").unwrap()).unwrap(),
    )
    .unwrap();
    assert!(call.has_unresolved_applicability());
    assert!(call.declaration(&analysis).is_some());
    for needle in ["helper ignored", "$head data"] {
        assert!(
            source_logical_procedure_call_at(
                source,
                &analysis,
                u32::try_from(source.find(needle).unwrap()).unwrap()
            )
            .is_none()
        );
    }
    assert!(
        call.declaration(&Analyser::new().analyse(source, "tcl8.6"))
            .is_none()
    );
}
#[test]
fn condition_created_local_command_refuses_the_global_fall_through() {
    crate::install_surfaces();
    // tclsh 8.6 / 9.0 print `local`: the condition always runs and defines
    // `::A::helper`, which the later call selects over `::helper`.
    let call = |source: &str| {
        let analysis = analyse(source);
        source_logical_procedure_call_at(
            source,
            &analysis,
            u32::try_from(source.rfind("helper}").unwrap()).unwrap(),
        )
    };
    assert!(
        call("proc ::helper {} {return global}\nnamespace eval A {if {[proc helper {} {return local}; list 0]} {}; helper}\n")
            .is_none_or(|call| call.has_unresolved_applicability())
    );
    // Without the condition-created command the global proc is selected.
    assert!(
        call("proc ::helper {} {return global}\nnamespace eval A {if {[list 0]} {}; helper}\n")
            .is_some()
    );
}
#[test]
fn logical_header_join_rejects_missing_source_input_config_and_foreign_word_data() {
    crate::install_surfaces();
    let source = "proc helper {value} {}\nhelper data\nset data helper\n";
    let analysis = analyse(source);
    let offset = u32::try_from(source.find("helper data").unwrap()).unwrap();
    let call = source_logical_procedure_call_at(source, &analysis, offset).unwrap();
    assert!(
        source_logical_procedure_call_at(
            source,
            &analysis,
            u32::try_from(source.rfind("helper").unwrap()).unwrap()
        )
        .is_none()
    );
    assert!(
        source_logical_procedure_call_at(
            "proc helper {value} {}\nhelper other\nset data helper\n",
            &analysis,
            offset
        )
        .is_none()
    );
    let mut stale = analysis.clone();
    stale.body_lexer_config = None;
    assert!(call.declaration(&stale).is_none());
    let mut stale = analysis.clone();
    stale.resolved_input = None;
    assert!(call.declaration(&stale).is_none());
}
#[test]
fn logical_body_calls_keep_recipe_evidence_without_recipe_free_withdrawal() {
    crate::install_surfaces();
    for (source, needle) in [
        ("proc recur {} {recur}\n", "recur}"),
        ("proc p {} {puts p; p}\n", "p}"),
    ] {
        let analysis = analyse(source);
        let offset = u32::try_from(source.rfind(needle).unwrap()).unwrap();
        let call = source_logical_procedure_call_at(source, &analysis, offset)
            .expect("own-body self-call keeps its recipe-owning receipt");
        assert!(call.declaration(&analysis).is_some(), "{source}");
    }
    // tclsh: invalid command name "::foo"; wrong # args: should be
    // "::foo a b"; invalid command name "::p".
    for source in [
        "proc foo {} {}\nif {[rename ::foo {}] eq \"\"} { ::foo }\n",
        "proc foo {} {}\nif {[proc ::foo {a b} {}] eq \"\"} { ::foo }\n",
        "namespace eval N { proc p {} {}; ::p }\n",
    ] {
        let analysis = analyse(source);
        let offset = u32::try_from(source.rfind("::").unwrap()).unwrap();
        assert!(
            source_logical_procedure_call_at(source, &analysis, offset).is_none(),
            "{source}"
        );
    }
}
