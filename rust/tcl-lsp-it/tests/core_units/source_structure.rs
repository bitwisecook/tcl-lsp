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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_model::source_structure::SourceSyntaxStructure;
use tcl_lexer::Span;

#[test]
fn commands_only_capture_keeps_current_original_regions_without_token_inventory() {
    super::install_surfaces();
    let source = "proc p {} {greet arg}; set value [greet arg]; set data {inert arg}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let commands = SourceSyntaxStructure::capture_commands(source, &analysis).unwrap();
    let full = SourceSyntaxStructure::capture(source, &analysis).unwrap();
    assert_eq!(commands, full.commands());
    let greet = commands
        .iter()
        .filter(|command| command.texts.first().is_some_and(|head| head == "greet"))
        .count();
    assert_eq!(greet, 2);
    assert!(
        !commands
            .iter()
            .any(|command| command.texts.first().is_some_and(|head| head == "inert"))
    );
    assert!(
        SourceSyntaxStructure::capture_commands(
            &source.replace("greet arg", "other arg"),
            &analysis,
        )
        .is_none()
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(SourceSyntaxStructure::capture_commands(source, &missing).is_none());
    let mut mismatched = analysis;
    let config = mismatched.body_lexer_config.as_mut().unwrap();
    config.strict_quoting = !config.strict_quoting;
    assert!(SourceSyntaxStructure::capture_commands(source, &mismatched).is_none());
}

#[test]
fn original_syntax_tokens_join_absolute_region_and_command_geometry() {
    super::install_surfaces();
    // naming.cli.original-source-highlight-geometry
    // docs/design/analysis/name-resolution-proofs/cli-original-source-highlight-geometry.md
    let source = "set data {café🙂;\nnotACommand}\nif {1} {  puts [list café🙂]; puts $value  }";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let analysis = Analyser::new().analyse(source, dialect);
        let structure = SourceSyntaxStructure::capture(source, &analysis).unwrap();
        let body = structure
            .lexical_regions()
            .iter()
            .find(|region| {
                &source[region.span().as_range()] == "  puts [list café🙂]; puts $value  "
            })
            .unwrap_or_else(|| panic!("missing genuine syntax body for {dialect}"));
        let start = u32::try_from(source.find("puts [list").unwrap()).unwrap();
        assert!(
            body.tokens()
                .iter()
                .any(|token| token.kind == tcl_lexer::TokenType::Esc
                    && token.span == Span::new(start, start + 4))
        );
        assert!(body.tokens().iter().any(|token| {
            token.kind == tcl_lexer::TokenType::Var && &source[token.span.as_range()] == "$value"
        }));
        let nested = structure
            .lexical_regions()
            .iter()
            .find(|region| &source[region.span().as_range()] == "list café🙂")
            .unwrap();
        assert_eq!(&source[nested.tokens()[0].span.as_range()], "list");
        assert!(structure.commands().iter().any(|command| {
            command
                .argv
                .first()
                .is_some_and(|head| head.span == nested.tokens()[0].span)
        }));
        assert!(
            !structure
                .lexical_regions()
                .iter()
                .any(|region| &source[region.span().as_range()] == "café🙂;\nnotACommand")
        );
        for region in structure.lexical_regions() {
            assert!(
                region
                    .tokens()
                    .iter()
                    .all(|token| region.span().start() <= token.span.start()
                        && token.span.end() <= region.span().end()
                        && source.get(token.span.as_range()).is_some())
            );
        }
        assert!(SourceSyntaxStructure::capture(&(source.to_owned() + " "), &analysis).is_none());
    }
}

#[test]
fn original_case_and_lambda_geometry_skip_data_and_keep_dynamic_subject() {
    super::install_surfaces();
    let source = "switch -- $choice {\n x {\n  puts [list arm]\n }\n}\napply {{} {\n puts [list lambda]\n}}\nlist {puts [list data]}\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let structure = SourceSyntaxStructure::capture(source, &analysis).unwrap();
    for name in ["list arm", "list lambda"] {
        assert!(
            structure
                .commands()
                .iter()
                .any(|command| &source[command.span.as_range()] == name),
            "{name}"
        );
    }
    assert!(
        !structure
            .commands()
            .iter()
            .any(|command| &source[command.span.as_range()] == "list data")
    );
}

#[test]
fn original_structure_retains_alias_body_and_bracket_geometry_after_ui_maps_clear() {
    super::install_surfaces();
    let source = concat!(
        "proc p {} {puts [list inner]}\n",
        "interp alias {} branch {} if 1\n",
        "branch {\n    puts [list chosen]\n    puts again\n}\n"
    );
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    analysis.all_procs.clear();
    analysis.global_scope.procs.clear();
    analysis.global_scope.children.clear();
    let structure = SourceSyntaxStructure::capture(source, &analysis).unwrap();
    for name in ["list inner", "list chosen"] {
        assert!(
            structure
                .commands()
                .iter()
                .any(|command| &source[command.span.as_range()] == name)
        );
    }
    assert!(
        structure
            .script_regions()
            .iter()
            .any(|(span, _)| source[span.as_range()].contains("puts again"))
    );
    assert!(SourceSyntaxStructure::capture(&source.replace("again", "other"), &analysis).is_none());
    analysis.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
    assert!(SourceSyntaxStructure::capture(source, &analysis).is_none());
}

#[test]
fn original_structure_uses_genuine_definition_wrappers_and_clears_ordinary_bodies() {
    super::install_surfaces();
    let source = "oo::class create C {self {method café {} {puts wrapper}}; if 1 {method café {} {puts immediate}}; method m {} {method ordinary {} {puts data}}}";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    let structure = SourceSyntaxStructure::capture(source, &analysis).unwrap();
    for body in ["puts wrapper", "puts immediate"] {
        assert!(
            structure
                .commands()
                .iter()
                .any(|command| &source[command.span.as_range()] == body)
        );
    }
    assert!(
        !structure
            .commands()
            .iter()
            .any(|command| &source[command.span.as_range()] == "puts data")
    );
    assert!(
        SourceSyntaxStructure::capture(&source.replace("wrapper", "changed"), &analysis).is_none()
    );
    analysis.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
    assert!(SourceSyntaxStructure::capture(source, &analysis).is_none());
}

#[test]
fn logical_procedure_structure_uses_current_declared_body_word() {
    super::install_surfaces();
    let source = "proc helper {value} {puts \"literal \\} ${value}\"}";
    let mut analysis = Analyser::new().analyse(source, "tcl");
    let structure = SourceSyntaxStructure::capture(source, &analysis).unwrap();
    assert!(
        structure
            .script_regions()
            .iter()
            .any(|(span, _)| source.get(span.as_range()) == Some("puts \"literal \\} ${value}\""))
    );
    analysis
        .all_procs
        .get_mut("::helper")
        .unwrap()
        .params
        .clear();
    assert_eq!(
        analysis
            .original_procedure_declarations()
            .next()
            .unwrap()
            .metadata()
            .params
            .len(),
        1
    );
    assert!(SourceSyntaxStructure::capture("changed", &analysis).is_none());
}
