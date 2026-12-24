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

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_model::positions::LspRange;
use tcl_ide_nav::definition::definition;
use tcl_lexer::LineIndex;

fn analyse(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6")
}

fn logical_procedure_navigation_analysis(source: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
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
fn logical_definition_calls_retain_original_alias_move_and_redefinition_headers() {
    crate::install_surfaces();
    let source = "proc join {first second} {}\ninterp alias {} joined {} join captured\njoined value\nrename join archived\nproc join {new} {}\narchived alpha beta\njoin one\n";
    let analysis = logical_procedure_navigation_analysis(source);
    assert!(analysis.allows_retained_logical_declaration_advice());
    for (needle, expected_line) in [("joined value", 0), ("archived alpha", 0), ("join one", 4)] {
        let offset = u32::try_from(source.find(needle).unwrap() + 1).unwrap();
        let position = LineIndex::new(source).position_at_utf16(offset, source);
        let call =
            tcl_binding::registry_invocation::source_structure::source_logical_procedure_call_at(
                source,
                &analysis,
                u32::try_from(source.find(needle).unwrap()).unwrap(),
            )
            .expect("the original call has a retained declaration");
        assert_eq!(
            call.declaration(&analysis)
                .unwrap()
                .metadata()
                .name_span
                .start(),
            if expected_line == 0 {
                5
            } else {
                u32::try_from(source.find("proc join {new}").unwrap() + 5).unwrap()
            }
        );
        let ranges = definition(source, position.line, position.character.get(), &analysis);
        assert_eq!(
            ranges
                .iter()
                .map(|range| range.start_line)
                .collect::<Vec<_>>(),
            vec![expected_line]
        );
    }
}

#[test]
fn logical_definition_call_refusals_do_not_resurrect_report_procedure_names() {
    crate::install_surfaces();
    let source = "proc helper {value} {}\nrename helper {}\nhelper ignored\ninterp alias {} builtin {} puts\nbuiltin text\nset data helper\n$head data\n";
    let analysis = logical_procedure_navigation_analysis(source);
    for needle in ["helper ignored", "builtin text", "$head data"] {
        let offset = u32::try_from(source.find(needle).unwrap()).unwrap();
        assert!(
            tcl_binding::registry_invocation::source_structure::source_logical_procedure_call_at(
                source, &analysis, offset,
            )
            .is_none()
        );
        let position = LineIndex::new(source).position_at_utf16(offset + 1, source);
        assert_eq!(
            definition(source, position.line, position.character.get(), &analysis),
            [] as [LspRange; 0]
        );
    }
    assert_eq!(
        definition(source, 5, 10, &analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    let changed = source.replace("helper ignored", "helper altered");
    assert_eq!(definition(&changed, 2, 1, &analysis), [] as [LspRange; 0]);
}

#[test]
fn logical_definition_call_requires_current_complete_analysis_input() {
    crate::install_surfaces();
    let source = "proc helper {value} {}\nhelper data\n";
    let analysis = logical_procedure_navigation_analysis(source);
    assert_eq!(definition(source, 1, 1, &analysis).len(), 1);
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert_eq!(definition(source, 1, 1, &missing), [] as [LspRange; 0]);
    let mut foreign = analysis.clone();
    foreign.resolved_input = Analyser::new().analyse(source, "tcl8.6").resolved_input;
    assert_eq!(definition(source, 1, 1, &foreign), [] as [LspRange; 0]);
}

#[test]
fn tn_a_proc_declaration_name_still_resolves_to_itself() {
    crate::install_surfaces();
    // TN — a declaration's own name token is an *argument* of `proc`,
    // so the head gate would refuse it; the declaration-site check runs
    // first and must keep answering.
    let src = "proc greet {name} { puts $name }\n";
    let analysis = analyse(src);
    let locs = definition(src, 0, 6, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 0, "{locs:?}");
}

#[test]
fn tp_definition_on_an_implicit_parent_namespace_answers_the_covering_prefix() {
    crate::install_surfaces();
    // `namespace eval ::p::q::r {}` really creates
    // `::p::q` (tclsh 8.6.16 / 9.0.4: `namespace exists ::p::q` is 1),
    // but the name is written nowhere on its own.  The answer is the
    // prefix of the deeper word that spells exactly it.
    let src = "namespace eval ::p::q::r {}\nnamespace children ::p::q\n";
    let analysis = analyse(src);
    // Line 1, col 20 — inside the `::p::q` reference.
    let locs = definition(src, 1, 20, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 0, "{locs:?}");
    assert_eq!(locs[0].start_character, 15, "{locs:?}");
    assert_eq!(
        locs[0].end_character, 21,
        "the answer must stop at `::p::q`, not cover `::p::q::r`: {locs:?}",
    );
}

#[test]
fn tn_a_declared_namespace_still_answers_its_own_block() {
    crate::install_surfaces();
    // TN — the implicit fallback only runs when nothing declares the
    // namespace outright.
    let src = "namespace eval ::p::q {}\nnamespace eval ::p::q::r {}\nnamespace children ::p::q\n";
    let analysis = analyse(src);
    let locs = definition(src, 2, 20, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 0, "{locs:?}");
}

/// Definition answers from the analysis' own retained grammar, and an
/// analysis whose metadata context is unavailable (an uninstalled pack
/// overlay, the real route) refuses. tclsh 8.4.20: `p` returns FIRST.
#[test]
fn definition_follows_the_retained_grammar_and_refuses_an_unavailable_context() {
    crate::install_surfaces();
    let source = "proc p {} {return FIRST}; p";
    let call = u32::try_from(source.rfind('p').unwrap()).unwrap();
    let analysis = Analyser::new().analyse(source, "tcl8.4").clone();
    assert_eq!(
        definition(source, 0, call, &analysis),
        [LspRange {
            start_line: 0,
            start_character: 5,
            end_line: 0,
            end_character: 6,
        }]
    );
    let unavailable = tcl_cli_support::diagnostics::standalone_findings(
        &tcl_cli_support::diagnostics::StandaloneDocument {
            source,
            file_path: None,
            dialect: tcl_catalogue::profile_for_dialect("tcl8.4"),
            registry: tcl_catalogue::registry_for_dialect("tcl8.4").facts(),
            pack_overlay: u64::MAX,
            external_call_sites: None,
            script_encoding: tcl_cmd_core::encoding::ScriptEncoding::Auto,
            defer_file_suppressions: false,
        },
        &std::collections::BTreeSet::new(),
    )
    .analysis;
    assert!(unavailable.analysis_context_unavailable.is_some());
    assert_eq!(
        definition(source, 0, call, &unavailable),
        [] as [LspRange; 0]
    );
}
