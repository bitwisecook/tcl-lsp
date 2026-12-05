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
use tcl_ide_model::source_structure::{SourceSyntaxCoverage, SourceSyntaxCoverageApplicability};

#[test]
fn checked_potential_source_retains_complete_nested_and_empty_inventories() {
    super::install_surfaces();
    for dialect in ["tcl8.6", "tcl9.0"] {
        for source in [
            "",
            "set first 1; set second [list value]",
            "if {1} {set nested 2}; set last 3",
        ] {
            let analysis = Analyser::new().analyse(source, dialect);
            let coverage = SourceSyntaxCoverage::capture(source, &analysis).unwrap();
            assert_eq!(
                coverage.applicability(source, &analysis),
                Some(SourceSyntaxCoverageApplicability::Complete),
                "{dialect}: {source}"
            );
            assert_eq!(
                coverage.commands(source, &analysis).unwrap().is_empty(),
                source.is_empty()
            );
        }
    }
}

#[test]
fn checked_potential_source_keeps_positives_with_unknown_body_and_parse_debt() {
    super::install_surfaces();
    for source in [
        "set before 1; $handler {set hidden 2}; set after 3",
        "set before 1; if {1} $body; set after 3",
        "set before 1; apply $lambda; set after 3",
        "set before 1; if {1} {set unfinished",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let coverage = SourceSyntaxCoverage::capture(source, &analysis).unwrap();
        assert!(
            coverage
                .commands(source, &analysis)
                .unwrap()
                .iter()
                .any(|cmd| cmd.span.start() == 0 && cmd.name() == "set"),
            "{source}"
        );
        assert_eq!(
            coverage.applicability(source, &analysis),
            Some(SourceSyntaxCoverageApplicability::Incomplete),
            "{source}"
        );
    }
}

#[test]
fn checked_potential_source_refuses_foreign_source_input_and_full_configuration() {
    super::install_surfaces();
    let source = "set first 1";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let mut changed_config = analysis.clone();
    changed_config
        .body_lexer_config
        .as_mut()
        .unwrap()
        .strict_quoting ^= true;
    let mut missing_input = analysis.clone();
    missing_input.resolved_input = None;
    let mut foreign_input = analysis.clone();
    foreign_input.resolved_input = Analyser::new()
        .analyse("puts foreign", "tcl9.0")
        .resolved_input;
    for (text, current) in [
        ("set other 1", &analysis),
        (source, &changed_config),
        (source, &missing_input),
        (source, &foreign_input),
    ] {
        assert!(SourceSyntaxCoverage::capture(text, current).is_none());
    }
}

#[test]
fn original_analysis_declared_body_roles_keep_syntax_separate_from_timing() {
    super::install_surfaces();
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "# tcl-lsp: stubs-begin\n# tcl-lsp: stub hold {script:body}\n# tcl-lsp: stubs-end\nhold {format source-only}";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let config = analysis.body_lexer_config.unwrap();
    let command =
        tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config).remove(0);
    let words = tcl_binding::registry_invocation::source_structure::source_declared_command_words(
        source, &analysis, &command,
    )
    .unwrap();
    assert_eq!(
        words
            .source_script_bodies_for(
                tcl_binding::registry_invocation::OriginalSourceScriptPurpose::Syntax
            )
            .len(),
        1
    );
    assert_eq!(
        words.source_script_bodies_for(
            tcl_binding::registry_invocation::OriginalSourceScriptPurpose::PotentialEvaluation
        ),
        [] as [tcl_binding::registry_invocation::OriginalDeclaredSourceScriptBody; 0]
    );
}
