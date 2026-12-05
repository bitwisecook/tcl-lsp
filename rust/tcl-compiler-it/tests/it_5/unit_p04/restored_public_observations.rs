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

//! Public observations of analyser behaviour whose private-state tests were
//! deleted from `tcl-compiler/src/analyser` (item 264a, package P04). Each
//! keeps the part of the former test that a public entry can see.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::class_hierarchy::original_metadata::original_source_self_method_references;
use tcl_model::input::ResolvedAnalysisInput;

/// An orphaned `finally` is W125 unless the script itself makes `finally` a
/// command. tclsh 8.4–9.1: `finally` alone is `invalid command name
/// "finally"`; after `interp alias {} finally {} puts`, `finally VALUE`
/// prints `VALUE`.
#[test]
fn w125_orphan_finally_is_withdrawn_by_a_script_alias() {
    crate::install_surfaces();
    for (source, reported) in [
        ("finally", true),
        ("interp alias {} finally {} puts; finally VALUE", false),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        assert_eq!(
            analysis
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == DiagCode::W125),
            reported,
            "{source}"
        );
    }
}

/// `${a{b}}` reads the variable `a{b}` in Tcl 9.0 (the name runs to the last
/// close brace), so the reference belongs to that variable. tclsh 9.0.4 and
/// 9.1.0 read the value set by `set {a{b}} V1`; 8.4–8.6 read `a{b` instead.
#[test]
fn braced_reference_with_a_literal_close_brace_names_the_whole_variable() {
    crate::install_surfaces();
    let source = "set {a{b}} VALUE\nputs ${a{b}}";
    let analysis = Analyser::new().analyse(source, "tcl9.0");
    let at = u32::try_from(source.find("${a{b}}").unwrap()).unwrap();
    assert!(
        analysis.global_scope.variables["a{b}"]
            .references
            .iter()
            .any(|span| span.start() == at)
    );
}

/// A retained analysis input fixes the variable grammar for every body: an
/// 8.4-grammar input named `tcl9.0` reads `${::a{b}c}` up to the first close
/// brace, the canonical `tcl9.0` profile up to the last, and per-item
/// analysis agrees with whole-document analysis under the same input.
#[test]
fn retained_input_keeps_variable_grammar_across_body_analysis() {
    crate::install_surfaces();
    let mut profile = tcl_registry::model::ingress::resolve_environment("tcl8.4")
        .unit_profile()
        .clone();
    profile.name = "tcl9.0";
    let profile = profile.intern();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
    );
    let source = "set \"::a{b\" 7\nset {::a{b}c} 8\nproc p {} {return ${::a{b}c}}\np\n";
    let full = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, "tcl9.0");
    let per_item = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse_per_item(source, "tcl9.0");
    assert!(full == per_item, "full and per-item analyses differ");
    assert_eq!(full.body_lexer_config, Some(input.lexer_config()));
    let references = |analysis: &tcl_diagnostics::analyser::types::AnalysisResult, name: &str| {
        analysis.global_scope.variables[name].references.len()
    };
    assert!(references(&full, "::a{b") > references(&full, "::a{b}c"));
    let canonical = Analyser::new().analyse(source, "tcl9.0");
    assert!(references(&canonical, "::a{b}c") > references(&canonical, "::a{b"));
}

/// `my ping` selectors resolve to own and inherited source methods: one per
/// call site, or one per candidate when sibling subclasses each define the
/// method a shared base body calls. tclsh 8.6 / 9.0 dispatch `my ping` to
/// the object's class's method in each case.
#[test]
fn self_selectors_retain_own_and_inherited_source_members() {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (source, expected) in [
            (
                "oo::class create C {method ping {} {}; method body {} {my ping; my ping}}",
                2,
            ),
            (
                "oo::class create Base {method ping {} {}}; oo::class create Child {superclass Base; method body {} {my ping}}",
                1,
            ),
            (
                "oo::class create Base {method body {} {my ping}}; oo::class create Child {superclass Base; method ping {} {}}",
                1,
            ),
            (
                "oo::class create Base {method body {} {my ping}}; oo::class create Left {superclass Base; method ping {} {}}; oo::class create Right {superclass Base; method ping {} {}}",
                2,
            ),
        ] {
            let analysis = Analyser::new().analyse(source, dialect);
            let references = original_source_self_method_references(source, &analysis)
                .expect("current partial source catalogue");
            assert_eq!(references.len(), expected, "{dialect}: {source}");
            for reference in references {
                assert_eq!(&source[reference.selector_span().as_range()], "ping");
                assert_eq!(reference.method().original_name_input().bytes(), b"ping");
            }
        }
    }
}
