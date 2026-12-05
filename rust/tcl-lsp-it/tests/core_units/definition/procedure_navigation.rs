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

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::positions::span_to_range;
use tcl_ide_nav::definition::definition;
use tcl_lexer::LineIndex;

fn logical_procedure_navigation_analysis(source: &str) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    tcl_irules::analyser()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

#[test]
fn logical_proc_targets_keep_displaced_original_declaration_locations() {
    crate::install_surfaces();
    let source = "proc repeated {first} {return $first}\nproc repeated {second} {return $second}\n";
    let analysis = logical_procedure_navigation_analysis(source);
    for line in [0, 1] {
        let hit = definition(source, line, 6, &analysis);
        assert_eq!(hit.len(), 1);
        assert_eq!(
            (
                hit[0].start_line,
                hit[0].start_character,
                hit[0].end_character
            ),
            (line, 5, 13)
        );
    }
}

#[test]
fn original_vendor_definition_uses_current_direct_source_headers() {
    crate::install_surfaces();
    for (dialect, source, cursor, declaration) in [
        (
            "f5-iapps",
            "proc helper {argument} {return $argument}\nhelper 1",
            7,
            "helper",
        ),
        ("f5-iapps", r"proc {p\uD800} {} {}", 9, r"p\uD800"),
        (
            "f5-irules",
            "when HTTP_REQUEST {set local 1}",
            9,
            "HTTP_REQUEST",
        ),
    ] {
        let analysis = tcl_irules::analyser().analyse(source, dialect);
        let start = u32::try_from(source.find(declaration).unwrap()).unwrap();
        let end = start + u32::try_from(declaration.len()).unwrap();
        let range = span_to_range(
            source,
            &LineIndex::new(source),
            tcl_lexer::Span::new(start, end),
        );
        assert_eq!(definition(source, 0, cursor, &analysis), [range]);
        assert_eq!(
            definition(&format!("# displaced\n{source}"), 0, cursor, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }
}

#[test]
fn original_proc_and_class_selection_uses_current_typed_publications() {
    crate::install_surfaces();
    let proc_source = r"proc p\uD800 {} {}
proc p\uD801 {} {}
p\uD800";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let analysis = tcl_irules::analyser().analyse(proc_source, dialect);
        let hit = definition(proc_source, 2, 1, &analysis);
        assert_eq!(hit.len(), 1, "{dialect}");
        assert_eq!(hit[0].start_line, 0, "{dialect}");
        assert_eq!(
            definition(&format!("{proc_source}\n# changed"), 2, 1, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }
}

#[test]
fn logical_simple_name_assistance_does_not_supply_call_target_authority() {
    crate::install_surfaces();
    let source = "namespace eval other {proc helper {value} {return $value}}\nhelper data\n";
    let analysis = logical_procedure_navigation_analysis(source);
    assert_eq!(
        definition(source, 1, 1, &analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
}
