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

//! Moved from `tcl-compiler/src/registry_invocation/source_structure/procedure.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
use tcl_diagnostics::analyser::types::AnalysisResult; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_lexer::SourceImage; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_binding::registry_invocation::source_structure::*;
use tcl_diagnostics::analyser::state::Analyser;

fn commands(source: &str, analysis: &AnalysisResult) -> Vec<tcl_source::segment::SegmentedCommand> {
    tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        analysis.body_lexer_config.unwrap(),
    )
}

#[test]
fn logical_procedure_roles_join_current_card_and_complete_original_argv() {
    crate::install_surfaces();
    let source = "proc café {value} {}; café {literal α}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let commands = commands(source, &analysis);
    let call = commands.last().unwrap();
    let roles = original_logical_procedure_arguments(source, &analysis, call)
        .expect("actual Logical call, allocation and current header card");
    assert!(roles.resolved_input().has_logical_source_name_context());
    assert_eq!(roles.declaration().metadata().params[0].name, "value");
    assert_eq!(
        roles.arguments()[0].literal_bytes(),
        Some("literal α".as_bytes())
    );
    assert_eq!(
        roles.bindings(),
        &[
            tcl_syntax::formal_params::FormalByteArgumentBinding::Value {
                parameter: 0,
                argument: 0,
            }
        ]
    );
    assert_eq!(
        roles.operands()[0].as_ref().unwrap().word(),
        roles.original_words().get(1)
    );
    assert!(roles.matches_source(
        &SourceImage::document(source),
        analysis.body_lexer_config.unwrap()
    ));
    assert!(roles.matches_registry(analysis.resolved_registry().unwrap()));
    assert!(original_procedure_arguments(source, &analysis, call).is_none());
    assert!(
        original_logical_procedure_arguments(
            &source.replace("literal α", "different"),
            &analysis,
            call,
        )
        .is_none()
    );
    for axis in 0..4 {
        let mut changed_call = call.clone();
        match axis {
            0 => changed_call.texts[0] = "other".into(),
            1 => changed_call.texts[1] = "other".into(),
            2 => changed_call.argv[1].span = changed_call.argv[0].span,
            3 => changed_call.word_fragments[1][0].token.span = changed_call.argv[0].span,
            _ => unreachable!(),
        }
        assert!(original_logical_procedure_arguments(source, &analysis, &changed_call).is_none());
    }
    let mut reporting = analysis.clone();
    reporting.all_procs.get_mut("::café").unwrap().params[0].name = "display-only".into();
    let original = original_logical_procedure_arguments(source, &reporting, call)
        .expect("original card signature remains independent of reporting rows");
    assert_eq!(original.declaration().metadata().params[0].name, "value");
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(original_logical_procedure_arguments(source, &missing, call).is_none());
}

#[test]
fn logical_procedure_roles_keep_captured_prefix_separate_from_written_anchors() {
    crate::install_surfaces();
    let source = "proc target {prefix value} {}; interp alias {} forwarded {} target PREFIX; forwarded LITERAL";
    let analysis = Analyser::new().analyse(source, "tcl");
    let commands = commands(source, &analysis);
    let roles = original_logical_procedure_arguments(source, &analysis, commands.last().unwrap())
        .expect("genuine captured prefix and selected Logical target");
    assert_eq!(roles.arguments().len(), 2);
    assert_eq!(
        roles.arguments()[0].literal_bytes(),
        Some(b"PREFIX".as_slice())
    );
    assert!(roles.operands()[0].is_none());
    assert_eq!(
        roles.operands()[1].as_ref().unwrap().span(),
        commands.last().unwrap().argv[1].span
    );
    assert_eq!(roles.bindings().len(), 2);
}

#[test]
fn logical_procedure_roles_refuse_unknown_effects_shadowing_and_formal_disagreement() {
    crate::install_surfaces();
    for source in [
        "proc target {value} {}; unknown_mutation; target LITERAL",
        "proc target {value} {}; target [unknown_operand]",
        "proc target {value} {}; target {*}{LITERAL}",
        "proc target {value} {}; rename target {}; target LITERAL",
        "proc target {value} {}; interp alias {} target {} puts; target LITERAL",
        "proc target {{optional DEFAULT} required} {}; target ONLY",
        "proc target {&value} {}; target LITERAL",
        "proc target {value value} {}; target FIRST SECOND",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let commands = commands(source, &analysis);
        assert!(
            original_logical_procedure_arguments(source, &analysis, commands.last().unwrap())
                .is_none(),
            "{source}"
        );
    }
}

#[test]
fn original_procedure_descriptor_precedes_selected_dialect_argument_binding() {
    crate::install_surfaces();
    // naming.source.original-procedure-argument-topology
    // docs/design/analysis/name-resolution-proofs/original-procedure-argument-topology.md
    let source = "proc target {{optional DEFAULT} required} {}; target ONLY";
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let analysis = Analyser::new().analyse(source, profile);
        let commands = commands(source, &analysis);
        let call = commands.last().unwrap();
        let descriptor =
            original_procedure_source_descriptor(source, &analysis, call).expect(profile);
        assert_eq!(descriptor.arguments().len(), 1);
        assert_eq!(descriptor.formals().parameters().len(), 2);
        assert_eq!(descriptor.formals().bindings(1).is_ok(), profile == "jim");
        assert_eq!(
            original_procedure_arguments(source, &analysis, call).is_some(),
            profile == "jim"
        );
        assert_eq!(descriptor.original_words()[0].span(), call.argv[0].span);
        assert_eq!(
            descriptor.operands()[0].as_ref().unwrap().word(),
            descriptor.original_words().get(1)
        );
        assert!(descriptor.matches_registry(analysis.resolved_registry().unwrap()));
        assert!(descriptor.matches_source(
            &SourceImage::document(source),
            analysis.body_lexer_config.unwrap()
        ));
        assert_eq!(
            descriptor.resolved_input(),
            analysis.resolved_input.as_ref().unwrap()
        );
    }
}

#[test]
fn original_procedure_descriptor_keeps_invalid_count_and_unknown_lookup_separate() {
    crate::install_surfaces();
    // naming.source.original-procedure-argument-topology
    // docs/design/analysis/name-resolution-proofs/original-procedure-argument-topology.md
    let source = "proc target {value} {}; target ONE TWO";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    let commands = commands(source, &analysis);
    let call = commands.last().unwrap();
    let descriptor = original_procedure_source_descriptor(source, &analysis, call).unwrap();
    assert_eq!(descriptor.arguments().len(), 2);
    assert!(descriptor.formals().bindings(2).is_err());
    assert!(original_procedure_arguments(source, &analysis, call).is_none());
    assert!(
        original_procedure_source_descriptor(&(source.to_owned() + " "), &analysis, call).is_none()
    );
    analysis
        .command_invocations
        .iter_mut()
        .find(|row| row.range.start() == call.argv[0].span.start())
        .unwrap()
        .original_lookup = None;
    assert!(original_procedure_source_descriptor(source, &analysis, call).is_none());
    assert!(original_procedure_arguments(source, &analysis, call).is_none());
}
