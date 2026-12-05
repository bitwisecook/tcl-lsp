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
use tcl_ide_names::procedure_symbol::{declarations, for_literal_name};
use tcl_lexer::SourceImage;

#[test]
fn logical_procedure_catalogue_keeps_every_original_header_and_source_coordinate() {
    crate::install_surfaces();
    let source = "namespace eval a {proc p {first} {}}; proc p {} {}; proc p {second} {}";
    let mut analysis = Analyser::new().analyse(source, "tcl");
    assert_eq!(declarations(source, &analysis).unwrap().len(), 3);
    assert_eq!(for_literal_name(source, &analysis, "p").unwrap().len(), 2);
    assert_eq!(
        for_literal_name(source, &analysis, "::a::p").unwrap().len(),
        1
    );
    assert_eq!(
        for_literal_name(source, &analysis, "b::p").unwrap(),
        [] as [&tcl_binding::declarations::ProcDef; 0]
    );
    analysis.all_procs.clear();
    analysis.superseded_procs.clear();
    analysis.dialect = "reporting label".into();
    assert_eq!(declarations(source, &analysis).unwrap().len(), 3);
    assert_eq!(for_literal_name(source, &analysis, "::p").unwrap().len(), 2);
    assert_eq!(
        for_literal_name(source, &analysis, "a::p").unwrap().len(),
        1
    );
    assert!(declarations(&source.replace("eval a", "eval b"), &analysis).is_none());
    let config = analysis.body_lexer_config.unwrap();
    analysis.body_lexer_config.as_mut().unwrap().strict_quoting = !config.strict_quoting;
    assert!(declarations(source, &analysis).is_none());
    analysis.body_lexer_config = Some(config);
    analysis.resolved_input = None;
    assert!(for_literal_name(source, &analysis, "p").is_none());
}

#[test]
fn logical_procedure_catalogue_refuses_unavailable_original_header() {
    crate::install_surfaces();
    let source = "proc stable {} {}; proc uncertain $formals {}";
    let analysis = Analyser::new().analyse(source, "tcl");
    assert!(declarations(source, &analysis).is_none());
    assert!(for_literal_name(source, &analysis, "stable").is_none());
    for source in [
        "proc stable {} {}; namespace eval n {proc uncertain $formals {}}",
        "proc stable {} {}; proc outer {} {proc uncertain $formals {}}",
        "proc stable {} {}; proc malformed {} {set unfinished [}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        assert!(declarations(source, &analysis).is_none(), "{source}");
        assert!(
            for_literal_name(source, &analysis, "stable").is_none(),
            "{source}"
        );
    }
}

#[test]
fn checked_logical_procedure_catalogue_refuses_unparsed_root_tail() {
    crate::install_surfaces();
    for (source, prefix_count) in [
        ("proc good {} {}; \"unterminated", 1),
        ("proc good {} {}; \"unterminated; proc after {} {}", 1),
        ("\"unterminated; proc after {} {}", 0),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let config = analysis.body_lexer_config.unwrap();
        let plan = tcl_lexer::native_script_words_in(
            SourceImage::document(source),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        assert!(plan.fatal_tail.is_some(), "{source}");
        assert_eq!(plan.commands.len(), prefix_count, "{source}");
        assert_eq!(
            analysis.logical_source_procedure_declarations().count(),
            prefix_count,
            "the positive prefix API remains independent: {source}"
        );
        assert!(declarations(source, &analysis).is_none(), "{source}");
        assert!(
            for_literal_name(source, &analysis, "good").is_none(),
            "{source}"
        );
        assert!(
            for_literal_name(source, &analysis, "after").is_none(),
            "{source}"
        );
    }
}

#[test]
fn original_procedure_tool_queries_keep_declarations_and_refuse_scope_guesses() {
    crate::install_surfaces();
    let source = "namespace eval a {proc duplicate {first} {}}\nnamespace eval z {proc duplicate {second} {}}\nproc p {} {}\nproc p {value} {}\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let mut analysis = Analyser::new().analyse(source, dialect);
        analysis.all_procs.clear();
        assert_eq!(
            declarations(source, &analysis).unwrap().len(),
            4,
            "{dialect}"
        );
        assert_eq!(
            for_literal_name(source, &analysis, "duplicate").unwrap(),
            [] as [&tcl_binding::declarations::ProcDef; 0]
        );
        let chosen = for_literal_name(source, &analysis, "z::duplicate").unwrap();
        assert_eq!(chosen.len(), 1, "{dialect}");
        assert_eq!(chosen[0].params[0].name, "second");
        assert_eq!(for_literal_name(source, &analysis, "p").unwrap().len(), 2);
        assert!(declarations(&format!("# changed\n{source}"), &analysis).is_none());
    }
}

#[test]
fn original_procedure_tool_literal_values_use_the_selected_native_ingress() {
    crate::install_surfaces();
    let source = "proc {a b} {} {}\nproc {é😀} {} {}\nproc {literal\\u0041} {} {}\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let analysis = Analyser::new().analyse(source, dialect);
        for name in ["a b", "é😀", r"literal\u0041"] {
            assert_eq!(
                for_literal_name(source, &analysis, name).unwrap().len(),
                1,
                "{dialect}: {name}"
            );
        }
        assert_eq!(
            for_literal_name(source, &analysis, "literalA").unwrap(),
            [] as [&tcl_binding::declarations::ProcDef; 0]
        );
    }
}
