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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_callback.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::AnalysisResult;

use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::command_binding::OriginalCallbackPrefix;
use tcl_compiler::command_binding::OriginalSourceCallbackProcedureRefusal;
use tcl_compiler::command_binding::OriginalSourceCallbackProcedureTargetKind;
use tcl_compiler::registry_invocation::source_structure::source_callback_procedure_target_at;

fn callback_prefix(analysis: &AnalysisResult, head: &[u8]) -> OriginalCallbackPrefix {
    analysis
        .command_invocations
        .iter()
        .filter_map(|invocation| invocation.original_callback_prefix.as_deref())
        .find(|prefix| prefix.name_input().bytes() == head)
        .expect("genuine original callback prefix")
        .clone()
}
fn at(source: &str, marker: &str) -> u32 {
    u32::try_from(source.find(marker).unwrap()).unwrap()
}

#[test]
fn original_callback_source_target_keeps_alias_capture_order_and_canonical_local_declaration() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    let source = "proc target {a b c d e} {}; interp alias {} inner {} target INNER; interp alias {} cb {} inner OUTER; lsort -command {cb BAKED} {3 1 2}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let prefix = callback_prefix(&analysis, b"cb");
    let lookup = source_callback_procedure_target_at(
        source,
        &analysis,
        at(source, "lsort -command"),
        &prefix,
    )
    .expect("original registration horizon");
    let target = lookup.target().expect("original local procedure");
    assert_eq!(
        target.kind(),
        OriginalSourceCallbackProcedureTargetKind::LocalProcedure
    );
    assert_eq!(
        target
            .captured_arguments()
            .iter()
            .map(|word| word.literal_bytes().unwrap())
            .collect::<Vec<_>>(),
        vec![b"INNER".as_slice(), b"OUTER".as_slice()]
    );
    assert_eq!(prefix.baked_argument_count(), 1);
    assert_eq!(
        target.argument_input(0).unwrap().original_word(),
        target.argument_word(0)
    );
    assert!(target.argument_word(0).unwrap().span().start() < lookup.registration().site().offset);
    assert_eq!(
        target
            .source_procedure(&analysis)
            .unwrap()
            .name_input()
            .bytes(),
        b"target"
    );
    assert_eq!(target.lineage().len(), 2);
    assert!(target.obligations().contains(
        &tcl_compiler::command_binding::SourceCommandTransitionObligation::OriginalCallbackTargetApplicability
    ));
    assert!(!lookup.permits_external_signature_lookup());
    assert!(
        source_callback_procedure_target_at(
            &source.replace("BAKED", "OTHER"),
            &analysis,
            at(source, "lsort -command"),
            &prefix
        )
        .is_none()
    );
}

#[test]
fn original_callback_source_target_keeps_alias_move_and_direct_target_canonical_name() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    for (source, head) in [
        (
            "proc target {a b c} {}; interp alias {} cb {} target FIXED; rename cb held; lsort -command held {3 1 2}",
            b"held".as_slice(),
        ),
        (
            "proc target {a b} {}; rename target held; lsort -command held {3 1 2}",
            b"held".as_slice(),
        ),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let prefix = callback_prefix(&analysis, head);
        let lookup = source_callback_procedure_target_at(
            source,
            &analysis,
            at(source, "lsort -command"),
            &prefix,
        )
        .unwrap();
        let target = lookup.target().expect(source);
        assert_eq!(
            target
                .source_procedure(&analysis)
                .unwrap()
                .name_input()
                .bytes(),
            b"target"
        );
        assert_eq!(target.declaration_name_input().unwrap().bytes(), b"target");
        assert_eq!(
            target.target_input().bytes(),
            if source.contains("rename cb") {
                b"target".as_slice()
            } else {
                b"held".as_slice()
            }
        );
        assert_eq!(
            target.source_slot().simple.as_bytes(),
            if source.contains("rename cb") {
                b"target".as_slice()
            } else {
                b"held".as_slice()
            }
        );
    }
}

#[test]
fn original_callback_source_target_distinguishes_alias_external_name_from_missing_direct_target() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    let source = "interp alias {} cb {} unseen FIXED; lsort -command cb {3 1 2}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let prefix = callback_prefix(&analysis, b"cb");
    let lookup = source_callback_procedure_target_at(
        source,
        &analysis,
        at(source, "lsort -command"),
        &prefix,
    )
    .unwrap();
    let target = lookup.target().expect("genuine held external target name");
    assert_eq!(
        target.kind(),
        OriginalSourceCallbackProcedureTargetKind::ExternalSourceName
    );
    assert_eq!(target.target_input().bytes(), b"unseen");
    assert_eq!(target.source_slot().simple.as_bytes(), b"unseen");
    assert!(target.source_procedure(&analysis).is_none());
    let source = "lsort -command unseen {3 1 2}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let prefix = callback_prefix(&analysis, b"unseen");
    let lookup = source_callback_procedure_target_at(source, &analysis, 0, &prefix).unwrap();
    assert_eq!(
        lookup.refusal(),
        Some(OriginalSourceCallbackProcedureRefusal::UnknownSourceTarget)
    );
    assert!(lookup.permits_external_signature_lookup());
}

#[test]
fn original_callback_source_target_refuses_relative_trigger_frame_and_keeps_absolute_scope_recipe()
{
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    for (head, refusal) in [("cb", true), ("::cb", false)] {
        let source = format!("proc cb {{a b c}} {{}}; trace add variable value read {{{head}}}");
        let analysis = Analyser::new().analyse(&source, "tcl8.6");
        let prefix = callback_prefix(&analysis, head.as_bytes());
        let lookup = source_callback_procedure_target_at(
            &source,
            &analysis,
            at(&source, "trace add"),
            &prefix,
        )
        .unwrap();
        assert_eq!(
            lookup.refusal() == Some(OriginalSourceCallbackProcedureRefusal::UnavailableScope),
            refusal
        );
        if refusal {
            assert!(!lookup.permits_external_signature_lookup());
        } else {
            assert!(
                lookup
                    .target()
                    .unwrap()
                    .source_procedure(&analysis)
                    .is_some()
            );
        }
    }
}
#[test]
fn original_callback_registration_retains_actual_installer_and_captured_operand_producer() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let installer = if dialect == "jimtcl" {
            "alias sortWith lsort -command {cb BAKED}"
        } else {
            "interp alias {} sortWith {} lsort -command {cb BAKED}"
        };
        let source = format!("proc cb {{a b c d}} {{}}; {installer}; sortWith {{2 1}}");
        let analysis = Analyser::new().analyse(&source, dialect);
        let prefix = callback_prefix(&analysis, b"cb");
        let registration = prefix.source_registration().expect(dialect);
        assert_eq!(
            registration.site().offset,
            at(&source, "sortWith {2 1}"),
            "{dialect}"
        );
        let producer = prefix
            .name_input()
            .original_static_list_container()
            .unwrap()
            .parent_word();
        assert!(producer.span().start() < registration.site().offset);
        assert_eq!(
            registration.original_words()[0].span().start(),
            registration.site().offset
        );
        assert!(registration.source_command().is_some());
        assert!(registration.source_instance().is_none());
        assert!(
            prefix.lookup().is_none(),
            "captured readonly prefix invents no Native lookup: {dialect}"
        );
        let signature = analysis
            .command_invocations
            .iter()
            .filter_map(|invocation| {
                tcl_compiler::analyser::InvocationCallbackSignature::callback_signature_lookup(
                    invocation,
                )
            })
            .find(|lookup| lookup.prefix().name_input() == prefix.name_input())
            .expect(dialect);
        assert_eq!(signature.original().registration(), registration);
        assert_eq!(
            signature
                .declaration()
                .unwrap()
                .name()
                .slot()
                .simple
                .as_bytes(),
            b"cb"
        );
        assert!(registration.obligations().contains(
            &tcl_compiler::command_binding::SourceCommandTransitionObligation::OriginalCallbackTargetApplicability
        ));
        assert!(
            source_callback_procedure_target_at(
                &source,
                &analysis,
                producer.span().start(),
                &prefix
            )
            .is_none()
        );
        assert!(
            source_callback_procedure_target_at(
                &format!("{source}\n"),
                &analysis,
                registration.site().offset,
                &prefix
            )
            .is_none()
        );
    }
}

#[test]
fn original_callback_registration_retains_factory_method_and_known_target_barrier() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    for (factory, receiver) in [
        ("struct::graph graph", "graph walk root -command ::cb"),
        (
            "set graph [struct::graph]",
            "$graph walk root -command ::cb",
        ),
    ] {
        for removed in [false, true] {
            let delete = if removed { "rename cb {}; " } else { "" };
            let source = format!(
                "# tcl-lsp: requires struct::graph\npackage require struct::graph; proc cb {{a b}} {{}}; {factory}; {delete}{receiver}"
            );
            let analysis = Analyser::new().analyse(&source, "tcl9.0");
            let prefix = callback_prefix(&analysis, b"::cb");
            let registration = prefix
                .source_registration()
                .expect("genuine registered method installer");
            assert_eq!(registration.site().offset, at(&source, receiver));
            assert!(registration.source_command().is_none());
            let instance = registration.source_instance().unwrap();
            assert_eq!(instance.instance().factory().command(), "struct::graph");
            assert_eq!(
                instance.handle_binding().is_some(),
                factory.starts_with("set ")
            );
            assert!(prefix.lookup().is_none());
            assert_eq!(
                prefix.scope(),
                None,
                "the package method frame stays unclassified"
            );
            assert!(registration.obligations().contains(
                &tcl_compiler::command_binding::SourceCommandTransitionObligation::UnavailableCallbackLookupFrame
            ));
            let lookup = source_callback_procedure_target_at(
                &source,
                &analysis,
                registration.site().offset,
                &prefix,
            )
            .unwrap();
            assert_eq!(lookup.registration(), registration);
            if removed {
                assert_eq!(
                    lookup.refusal(),
                    Some(OriginalSourceCallbackProcedureRefusal::KnownSourceBarrier)
                );
                assert!(!lookup.permits_external_signature_lookup());
            } else {
                assert_eq!(
                    lookup
                        .target()
                        .unwrap()
                        .source_procedure(&analysis)
                        .unwrap()
                        .name_input()
                        .bytes(),
                    b"cb"
                );
            }
        }
    }
}
#[test]
fn original_callback_unknown_scope_retains_prefix_without_relative_frame_donation() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    for head in ["cb", "::cb"] {
        let source = format!(
            "# tcl-lsp: requires smtp\npackage require smtp; proc cb {{a}} {{}}; smtp::sendmessage $t -tlspolicy {head}"
        );
        let analysis = Analyser::new().analyse(&source, "tcl9.0");
        let prefix = callback_prefix(&analysis, head.as_bytes());
        assert_eq!(prefix.scope(), None);
        assert!(prefix.lookup().is_none());
        let registration = prefix
            .source_registration()
            .expect("whole source installer");
        assert!(registration.obligations().contains(
            &tcl_compiler::command_binding::SourceCommandTransitionObligation::UnavailableCallbackLookupFrame
        ));
        let lookup = source_callback_procedure_target_at(
            &source,
            &analysis,
            registration.site().offset,
            &prefix,
        )
        .unwrap();
        if head == "cb" {
            assert_eq!(
                lookup.refusal(),
                Some(OriginalSourceCallbackProcedureRefusal::UnavailableScope)
            );
            assert!(!lookup.permits_external_signature_lookup());
        } else {
            assert_eq!(
                lookup
                    .target()
                    .unwrap()
                    .source_procedure(&analysis)
                    .unwrap()
                    .name_input()
                    .bytes(),
                b"cb"
            );
        }
    }
}
#[test]
fn original_package_callback_receipts_require_selected_package_availability() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    for source in [
        "proc cb {a b} {}; struct::graph graph; graph walk root -command ::cb",
        "proc cb {a} {}; smtp::sendmessage message -tlspolicy ::cb",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl9.0");
        assert!(
            !analysis.command_invocations.iter().any(|invocation| {
                invocation
                    .original_callback_prefix
                    .as_ref()
                    .is_some_and(|prefix| prefix.name_input().bytes() == b"::cb")
            }),
            "unavailable schema cannot issue an original package callback: {source}"
        );
    }
}

#[test]
fn original_callback_source_target_keeps_held_target_name_and_known_refusal_boundary() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    for source in [
        "proc target {a b c} {}; interp alias {} cb {} target FIXED; rename target held; lsort -command cb {3 1 2}",
        "proc target {a b c} {}; interp alias {} cb {} target FIXED; rename target {}; lsort -command cb {3 1 2}",
        "proc cb {a b c} {}; rename cb {}; lsort -command cb {3 1 2}",
        "interp alias {} a {} b; interp alias {} b {} a; lsort -command a {3 1 2}",
        "proc cb {a b c} {}; interp alias {} cb child target FIXED; lsort -command cb {3 1 2}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let head = if source.contains("-command a ") {
            b"a".as_slice()
        } else {
            b"cb".as_slice()
        };
        let _prefix = callback_prefix(&analysis, head);
    }
    let source = "proc target {a b c} {}; interp alias {} cb {} target FIXED; rename target held; proc target {a b c d} {}; lsort -command {cb BAKED} {3 1 2}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let prefix = callback_prefix(&analysis, b"cb");
    let lookup = source_callback_procedure_target_at(
        source,
        &analysis,
        at(source, "lsort -command"),
        &prefix,
    )
    .unwrap();
    let target = lookup
        .target()
        .expect("held alias name joins the genuine replacement declaration");
    assert_eq!(
        target
            .source_procedure(&analysis)
            .unwrap()
            .declaration_site()
            .offset,
        at(source, "proc target {a b c d}")
    );
    assert_eq!(
        target.captured_arguments()[0].literal_bytes(),
        Some(b"FIXED".as_slice())
    );
    assert_eq!(prefix.baked_argument_count(), 1);
    assert!(target.obligations().contains(
        &tcl_compiler::command_binding::SourceCommandTransitionObligation::UnknownEarlierMutation
    ));
}
