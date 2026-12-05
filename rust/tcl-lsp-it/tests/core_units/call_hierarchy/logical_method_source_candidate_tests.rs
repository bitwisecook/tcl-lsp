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
use tcl_ide_nav::call_hierarchy::{outgoing_calls, prepare, unresolved_outgoing_calls};
use tcl_model::input::ResolvedAnalysisInput;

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

fn method(
    source: &str,
    analysis: &AnalysisResult,
) -> tcl_ide_nav::call_hierarchy::CallHierarchyItem {
    let offset = u32::try_from(source.find("method m").unwrap() + "method ".len()).unwrap();
    prepare(source, 0, offset, analysis).remove(0)
}

#[test]
fn method_proc_source_candidates_keep_unknown_namespace_and_mutation_alternatives() {
    super::super::install_surfaces();
    let source = "proc helper {} {}; oo::class create C {method m {} {unknown; helper; ::helper}}";
    let analysis = analyse(source);
    let item = method(source, &analysis);
    let profile = analysis.resolved_profile().unwrap();
    let outgoing = outgoing_calls(source, profile, &item, &analysis);
    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0].from_ranges.len(), 1);
    let absolute = u32::try_from(source.find("::helper").unwrap()).unwrap();
    assert_eq!(outgoing[0].from_ranges[0].start_character, absolute);
    let unresolved = unresolved_outgoing_calls(source, profile, &item, &analysis);
    assert!(unresolved.iter().any(|call| call.name == "helper"));
    assert!(unresolved.iter().any(|call| call.name == "::helper"));
}

#[test]
fn method_proc_source_candidates_preserve_duplicate_headers_and_class_occupancy() {
    super::super::install_surfaces();
    for source in [
        "proc helper {} {}; proc helper {} {}; oo::class create C {method m {} {::helper}}",
        "oo::class create helper {}; oo::class create C {method m {} {::helper}}",
    ] {
        let analysis = analyse(source);
        let item = method(source, &analysis);
        let outgoing = outgoing_calls(
            source,
            analysis.resolved_profile().unwrap(),
            &item,
            &analysis,
        );
        assert!(
            outgoing.iter().all(|call| call.to.name != "::helper"),
            "{outgoing:?}"
        );
    }
}
