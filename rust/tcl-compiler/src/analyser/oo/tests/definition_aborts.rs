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

//! W315: a class or per-object definition that cannot run, and the move records behind it.

use super::*;

fn logical_object_abort_analyser() -> Analyser {
    let profile = tcl_dialect::DialectProfile::projected_from_point(
        "explicit-object-abort-advice",
        &[],
        "Logical object definition advice",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    )
    .intern();
    let input = super::super::super::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry(),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    );
    assert!(input.has_logical_source_name_context());
    Analyser::new().with_resolved_input(input)
}

fn injected_class_abort_candidates() -> ClassDef {
    ClassDef {
        definition_aborts: [
            DefinitionAbortKind::MissingMember,
            DefinitionAbortKind::DestinationExists,
            DefinitionAbortKind::RenameToItself,
        ]
        .into_iter()
        .map(|kind| DefinitionAbort {
            kind,
            member: "missing".to_owned(),
            span: Span::new(0, 1),
        })
        .collect(),
        retracted_members: vec![MemberRetractionRecord::deletion(
            "missing".to_owned(),
            MemberSide::Instance,
        )],
        ..Default::default()
    }
}

#[test]
fn original_class_abort_refuses_native_and_hosted_reporting_tables() {
    // naming.diagnostics.original-definition-abort-admission
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-definition-abort-admission.md
    // Positive injected candidates check admission, not runtime retractions.
    let source = "oo::class create C {deletemethod ghost; method ghost {} {}}";
    for dialect in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jimtcl",
        "f5-irules",
        "f5-tmsh",
        "f5-iapps",
    ] {
        let mut analyser = Analyser::new();
        analyser.result = analyser.analyse(source, dialect);
        assert!(!has_w315(&analyser.result), "{dialect}");
        analyser.result.lexical_declaration_advice = true;
        analyser.result.dialect = "explicit-object-abort-advice".to_owned();
        analyser.result.original_vendor_source_names.clear();
        analyser.result.all_classes.clear();
        let mut class = injected_class_abort_candidates();
        assert_eq!(class.definition_aborts.len(), 3);
        assert!(!class.via_define);
        analyser.emit_w315_definition_cannot_run(&mut class);
        assert!(
            !has_w315(&analyser.result),
            "{dialect}: reports grant no Native closure"
        );
        assert_eq!(
            class.definition_aborts,
            [] as [crate::analyser::types::DefinitionAbort; 0]
        );
        assert_eq!(class.retracted_members.len(), 1);
    }
}

#[test]
fn original_class_abort_refuses_missing_retained_input() {
    // naming.diagnostics.original-definition-abort-admission
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-definition-abort-admission.md
    let mut analyser = Analyser::new();
    analyser.result.lexical_declaration_advice = true;
    analyser.result.dialect = "explicit-object-abort-advice".to_owned();
    assert!(analyser.result.resolved_input.is_none());
    let mut class = injected_class_abort_candidates();
    analyser.emit_w315_definition_cannot_run(&mut class);
    assert!(!has_w315(&analyser.result));
    assert_eq!(
        class.definition_aborts,
        [] as [crate::analyser::types::DefinitionAbort; 0]
    );
    assert_eq!(class.retracted_members.len(), 1);
}

#[test]
fn original_class_abort_keeps_retained_logical_advice_despite_report_mutations() {
    // naming.diagnostics.original-definition-abort-admission
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-definition-abort-admission.md
    let mut analyser = logical_object_abort_analyser();
    analyser.result = analyser.analyse("", "explicit-object-abort-advice");
    assert!(analyser.result.allows_retained_logical_declaration_advice());
    analyser.result.dialect = "tcl9.0".to_owned();
    analyser.result.all_classes.clear();
    analyser.result.command_invocations.clear();
    analyser.result.all_procs.clear();
    let mut class = injected_class_abort_candidates();
    analyser.emit_w315_definition_cannot_run(&mut class);
    assert_eq!(w315_messages(&analyser.result).len(), 3);
    assert_eq!(
        class.definition_aborts,
        [] as [crate::analyser::types::DefinitionAbort; 0]
    );
    assert_eq!(
        class.retracted_members,
        [] as [crate::analyser::types::MemberRetractionRecord; 0]
    );
    analyser.result.lexical_declaration_advice = false;
    let mut withdrawn = injected_class_abort_candidates();
    analyser.emit_w315_definition_cannot_run(&mut withdrawn);
    assert_eq!(w315_messages(&analyser.result).len(), 3);
    assert_eq!(
        withdrawn.definition_aborts,
        [] as [crate::analyser::types::DefinitionAbort; 0]
    );
    assert_eq!(withdrawn.retracted_members.len(), 1);
}

fn inject_object_abort_candidates(analyser: &mut Analyser) {
    analyser
        .result
        .instance_classes
        .insert("owned".to_owned(), "::C".to_owned());
    analyser
        .result
        .created_instance_commands
        .insert("owned".to_owned());
    analyser.result.object_methods.clear();
    analyser.objdefine_unresolved_receiver = false;
    for kind in [
        DefinitionAbortKind::MissingMember,
        DefinitionAbortKind::DestinationExists,
        DefinitionAbortKind::RenameToItself,
    ] {
        analyser.objdefine_abort_candidates.push(
            super::super::super::state::ObjdefineAbortCandidate {
                abort: DefinitionAbort {
                    kind,
                    member: "missing".to_owned(),
                    span: Span::new(0, 1),
                },
                receiver: "owned".to_owned(),
                prior_state_conditional: false,
            },
        );
    }
}

#[test]
fn original_object_abort_refuses_native_and_hosted_reporting_tables() {
    // naming.diagnostics.original-object-abort-admission
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-object-abort-admission.md
    // Injected report candidates test admission, without asserting execution.
    let source =
        "oo::class create C {}\nset o [C new]\noo::objdefine $o {method a {} {}; renamemethod a a}";
    for dialect in [
        "tcl8.4",
        "tcl8.5",
        "tcl8.6",
        "tcl9.0",
        "tcl9.1",
        "jimtcl",
        "f5-irules",
        "f5-tmsh",
        "f5-iapps",
    ] {
        let mut analyser = Analyser::new();
        analyser.result = analyser.analyse(source, dialect);
        assert!(!has_w315(&analyser.result), "{dialect}");
        analyser.result.lexical_declaration_advice = true;
        analyser.result.dialect = "explicit-object-abort-advice".to_owned();
        inject_object_abort_candidates(&mut analyser);
        assert_eq!(analyser.objdefine_abort_candidates.len(), 3);
        analyser.flush_objdefine_abort_diagnostics();
        assert!(
            !has_w315(&analyser.result),
            "{dialect}: report maps grant no Native table"
        );
        assert_eq!(
            analyser.objdefine_abort_candidates,
            [] as [crate::analyser::state::ObjdefineAbortCandidate; 0]
        );
    }
}

#[test]
fn original_object_abort_refuses_missing_retained_input() {
    // naming.diagnostics.original-object-abort-admission
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-object-abort-admission.md
    let mut analyser = Analyser::new();
    analyser.result.lexical_declaration_advice = true;
    assert!(analyser.result.resolved_input.is_none());
    inject_object_abort_candidates(&mut analyser);
    analyser.flush_objdefine_abort_diagnostics();
    assert!(!has_w315(&analyser.result));
    assert_eq!(
        analyser.objdefine_abort_candidates,
        [] as [crate::analyser::state::ObjdefineAbortCandidate; 0]
    );
}

#[test]
fn original_object_abort_keeps_explicit_logical_advice_despite_report_label() {
    // naming.diagnostics.original-object-abort-admission
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-object-abort-admission.md
    let mut analyser = logical_object_abort_analyser();
    analyser.result = analyser.analyse("", "explicit-object-abort-advice");
    assert!(analyser.result.allows_lexical_declaration_advice());
    assert!(
        analyser
            .result
            .resolved_input
            .as_ref()
            .unwrap()
            .has_logical_source_name_context()
    );
    analyser.result.dialect = "tcl9.0".to_owned();
    inject_object_abort_candidates(&mut analyser);
    analyser.flush_objdefine_abort_diagnostics();
    assert_eq!(w315_messages(&analyser.result).len(), 3);
}

#[test]
fn missing_class_source_cannot_publish_native_definition_stubs() {
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    let source = "oo::define ::C {deletemethod m}; oo::define ::D {renamemethod old new}";
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1", "f5-irules"] {
        let result = Analyser::new().analyse(source, profile);
        assert!(!result.all_classes.contains_key("::C"), "{profile}");
        assert!(!result.all_classes.contains_key("::D"), "{profile}");
    }
    let mut missing = logical_object_abort_analyser();
    let mut baseline = logical_object_abort_analyser();
    missing.result = baseline.analyse(source, "explicit-object-abort-advice");
    assert!(missing.result.all_classes.contains_key("::C"));
    missing.result.resolved_input = None;
    missing.result.all_classes.clear();
    missing.source = source.to_owned().into();
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        missing.lexer_config(),
    )
    .remove(0);
    assert!(missing.handle_oo_define_command(
        command.name(),
        command.args(),
        command.arg_tokens(),
        command.arg_single_token(),
        &[],
    ));
    assert!(missing.result.all_classes.is_empty());
}
