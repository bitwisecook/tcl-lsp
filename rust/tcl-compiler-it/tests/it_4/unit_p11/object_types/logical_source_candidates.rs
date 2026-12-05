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

//! Moved from `tcl-compiler/src/object_types/logical_source_candidates.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::state::Analyser;
use tcl_diagnostics::analyser::types::AnalysisResult;
use tcl_lexer::NativeWord;

fn original_head(analysis: &AnalysisResult, offset: u32) -> NativeWord {
    let input = analysis.resolved_input.as_ref().unwrap();
    let image = analysis
        .retained_command_realm()
        .unwrap()
        .original_source_image()
        .unwrap();
    tcl_lexer::native_script_words_in(
        image.clone(),
        tcl_lexer::Span::new(0, u32::try_from(image.bytes().len()).unwrap()),
        input.lexer_config(),
    )
    .unwrap()
    .commands
    .into_iter()
    .find(|command| {
        command
            .words
            .first()
            .is_some_and(|word| word.span().start() == offset)
    })
    .unwrap()
    .words
    .remove(0)
}
#[test]
fn logical_receiver_candidates_keep_unrelated_original_procedure_scopes() {
    crate::install_surfaces();
    let source = "proc unrelated {} {return VALUE}\noo::class create C {method m {} {}}\nset object [C new]\n$object m";
    let analysis = Analyser::new().analyse(source, "tcl");
    let head = original_head(
        &analysis,
        u32::try_from(source.rfind("$object").unwrap()).unwrap(),
    );
    let registry = analysis.resolved_registry().unwrap();
    let candidates = analysis
        .logical_source_receiver_class_candidates(&head, registry)
        .expect("unrelated original proc cannot withdraw the top-level source owner");
    assert!(candidates.classes().any(|class| class == "::C"));
    assert!(candidates.has_unknown_residual());
    assert_eq!(
        analysis.object_handle_facts.proven_reads,
        [] as [tcl_compiler::object_types::ObjectHandleRead; 0]
    );
    assert_eq!(
        analysis.object_handle_facts.physical_type_reads,
        [] as [tcl_compiler::object_types::PhysicalObjectTypeReadEvidence; 0]
    );
}

#[test]
fn logical_assignment_candidates_keep_literal_data_separate_from_reads() {
    crate::install_surfaces();
    for (value, expected) in [
        ("$object", true),
        (r#""$object""#, true),
        ("{$object}", false),
        ("{[C new]}", false),
        ("prefix$object", false),
    ] {
        let source = format!(
            "oo::class create C {{method longMethod {{}} {{}}}}\nset object [C new]\nset alias {value}\n$alias longMet"
        );
        let analysis = Analyser::new().analyse(&source, "tcl");
        let registry = analysis.resolved_registry().unwrap();
        let head = original_head(
            &analysis,
            u32::try_from(source.rfind("$alias").unwrap()).unwrap(),
        );
        let classes = analysis.logical_source_receiver_class_candidates(&head, registry);
        assert_eq!(classes.is_some(), expected, "{value}");
        if let Some(classes) = classes {
            assert!(classes.classes().any(|class| class == "::C"));
            assert!(classes.has_unknown_residual());
        }
        assert_eq!(
            analysis.object_handle_facts.proven_reads,
            [] as [tcl_compiler::object_types::ObjectHandleRead; 0]
        );
        assert_eq!(
            analysis.object_handle_facts.physical_type_reads,
            [] as [tcl_compiler::object_types::PhysicalObjectTypeReadEvidence; 0]
        );
    }
}
