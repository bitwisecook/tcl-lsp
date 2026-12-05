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
        [] as [tcl_model::class_members::DefinitionAbort; 0]
    );
    assert_eq!(class.retracted_members.len(), 1);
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
