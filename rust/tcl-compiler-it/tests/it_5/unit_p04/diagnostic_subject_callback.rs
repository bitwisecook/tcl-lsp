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

//! Moved from `tcl-compiler/src/analyser/diagnostic_subject/callback.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::analyser::ItemKind;
use tcl_compiler::analyser::SourceDeclarationSignature;

use tcl_compiler::analyser::*;
use tcl_compiler::command_binding::OriginalCallbackPrefix;
use tcl_compiler::command_binding::OriginalSourceCallbackProcedureTarget;
use tcl_compiler::signature_scan::formal_count::SourceFormalCountOrigin;
use tcl_core_types::DiagCode;
use tcl_lexer::SourceChannel;
use tcl_lexer::Span;

use tcl_compiler::analyser::{Analyser, ItemTree};

#[test]
fn package_callback_source_counts_follow_selected_positional_and_instance_grammar() {
    crate::install_surfaces();
    for (package, command, expected) in [
        (
            "mime",
            "mime::getbody $token -command ::cb",
            SourceCallbackArgumentCounts::AtLeast(1),
        ),
        (
            "smtp",
            "smtp::sendmessage $token -tlspolicy ::cb",
            SourceCallbackArgumentCounts::Finite(vec![2]),
        ),
        (
            "struct::graph",
            "struct::graph owned; owned walk root -command ::cb",
            SourceCallbackArgumentCounts::Finite(vec![3]),
        ),
        (
            "struct::tree",
            "struct::tree owned; owned walkproc root ::cb",
            SourceCallbackArgumentCounts::Finite(vec![3]),
        ),
    ] {
        let source = format!(
            "# tcl-lsp: requires {package}\npackage require {package}\nproc cb {{}} {{}}\n{command}"
        );
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(&source, "tcl9.0");
        let headers = ItemTree::from_analysis(&analysis, &analyser.ensemble_namespaces)
            .sigs()
            .into_iter()
            .filter_map(|signature| signature.original_declaration)
            .collect::<Vec<_>>();
        let selection = analysis
            .command_invocations
            .iter()
            .find_map(|invocation| {
                let selected = invocation.original_callback_signature_lookup.as_ref()?;
                (selected.prefix().name_input().bytes() == b"::cb").then_some(selected)
            })
            .expect(&source);
        let subject =
            SourceCallbackAritySubject::from_source_lookup(Arc::clone(selection), &headers)
                .expect(&source);
        assert_eq!(subject.issue().code(), DiagCode::E003, "{source}");
        assert_eq!(subject.argument_counts(), &expected, "{source}");
        assert!(subject.source_lookup().is_some());
    }
}

#[test]
fn original_callback_subject_retains_prefix_counts_headers_and_source_purpose() {
    crate::install_surfaces();
    // naming.diagnostic.original-callback-signature-subject
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-callback-signature-subject.md
    // Source assistance only: lsort/trace are not executed here.
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let suffix = "lsort -command {cb fixed} {3 1 2}";
        let source = format!("proc cb {{a b}} {{return 0}}\nproc target {{}} {{}}\n{suffix}");
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(&source, dialect);
        let headers = ItemTree::from_analysis(&analysis, &analyser.ensemble_namespaces)
            .sigs()
            .into_iter()
            .filter_map(|sig| sig.original_declaration)
            .collect::<Vec<_>>();
        let invocation = analysis
            .command_invocations
            .iter()
            .find(|inv| {
                inv.original_callback_prefix
                    .as_ref()
                    .is_some_and(|prefix| prefix.name_input().bytes() == b"cb")
            })
            .expect(dialect);
        let prefix = Arc::clone(invocation.original_callback_prefix.as_ref().unwrap());
        let subject =
            SourceCallbackAritySubject::from_source_signatures(prefix, &headers).expect(dialect);
        assert_eq!(
            subject.argument_counts(),
            &SourceCallbackArgumentCounts::Finite(vec![3])
        );
        assert_eq!(subject.issue().code(), DiagCode::E003);
        assert_eq!(subject.declarations().len(), 1);
        assert!(subject.prefix().name_input().original_word_key().is_none());
        assert_eq!(&source[subject.span().as_range()], "cb");
        let mut changed = invocation.clone();
        changed.name = "different display".into();
        changed.range = Span::new(0, 1);
        changed.callback_baked_args = usize::MAX;
        changed.callback_arity = Some(tcl_registry::AppendedArity::Unknown);
        let retained = SourceCallbackAritySubject::from_source_signatures(
            Arc::clone(changed.original_callback_prefix.as_ref().unwrap()),
            &headers,
        )
        .unwrap();
        assert_eq!(
            retained, subject,
            "mutable reporting fields cannot issue source facts"
        );
    }
}
#[test]
fn original_absolute_trace_subject_retains_source_signature_without_trigger_frame() {
    crate::install_surfaces();
    // naming.diagnostic.original-callback-signature-subject
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-callback-signature-subject.md
    // Qualification supplies target geometry only. No triggering frame,
    // installed trace, future command occupancy or actual argv is observed.
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = "proc ::cb {a b c} {}\ntrace add execution target {enter leave} ::cb";
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(source, dialect);
        let headers = ItemTree::from_analysis(&analysis, &analyser.ensemble_namespaces)
            .sigs()
            .into_iter()
            .filter_map(|sig| sig.original_declaration)
            .collect::<Vec<_>>();
        let prefix = analysis
            .command_invocations
            .iter()
            .find_map(|inv| inv.original_callback_prefix.as_ref())
            .expect(dialect);
        assert_eq!(
            prefix.scope(),
            Some(tcl_registry::ScriptLookupScope::TriggerFrame)
        );
        assert!(prefix.lookup().unwrap().original_naming_scope().is_none());
        let subject =
            SourceCallbackAritySubject::from_source_signatures(Arc::clone(prefix), &headers)
                .unwrap();
        assert_eq!(
            subject.argument_counts(),
            &SourceCallbackArgumentCounts::Finite(vec![2, 4])
        );
        assert_eq!(
            subject.issue(),
            SourceCallbackArityIssue::TooFew {
                supplied: 2,
                expected_minimum: 3
            }
        );
    }
}

#[test]
fn original_callback_subject_withdraws_unknown_counts_and_missing_frame() {
    crate::install_surfaces();
    // naming.diagnostic.original-callback-signature-subject
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-callback-signature-subject.md
    for source in [
        "proc cb $params {}; lsort -command cb {1 2}",
        "oo::class create cb {}; lsort -command cb {1 2}",
        "proc cb {a b} {}; trace add variable x write cb",
        "proc cb {a b} {}; trace add execution target {enter leave} cb",
        "proc cb {a b} {}; lsort -command cb {1 2}",
        "proc cb {a b c} {}; fcopy $in $out -command cb",
    ] {
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(source, "tcl9.0");
        let headers = ItemTree::from_analysis(&analysis, &analyser.ensemble_namespaces)
            .sigs()
            .into_iter()
            .filter_map(|sig| sig.original_declaration)
            .collect::<Vec<_>>();
        assert!(
            analysis
                .command_invocations
                .iter()
                .filter_map(|inv| inv.original_callback_prefix.as_ref())
                .all(|prefix| SourceCallbackAritySubject::from_source_signatures(
                    Arc::clone(prefix),
                    &headers
                )
                .is_none()),
            "{source}"
        );
    }
}
fn sorting_signature_lookup(
    analysis: &tcl_compiler::analyser::AnalysisResult,
) -> &Arc<SourceCallbackSignatureLookup> {
    analysis
        .command_invocations
        .iter()
        .find_map(|row| {
            row.original_callback_signature_lookup
                .as_ref()
                .filter(|selection| {
                    selection.prefix().appended_arity()
                        == Some(tcl_registry::AppendedArity::Exactly(2))
                })
        })
        .expect("authentic sorting callback source lookup")
}

#[test]
fn original_callback_alias_signature_composes_separate_capture_counts() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    // Source signature control; native public args/order are independently recorded.
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let alias = if dialect == "jimtcl" {
            "alias cb target FIXED"
        } else {
            "interp alias {} cb {} target FIXED"
        };
        let source = format!("proc target {{a b c d}} {{}}\n{alias}\nlsort -command cb {{2 1}}");
        let analysis = Analyser::new().analyse(&source, dialect);
        let selection = sorting_signature_lookup(&analysis);
        let subject =
            SourceCallbackAritySubject::from_source_lookup(Arc::clone(selection), &[]).unwrap();
        assert_eq!(
            subject.argument_counts(),
            &SourceCallbackArgumentCounts::Finite(vec![3]),
            "{dialect}"
        );
        assert_eq!(subject.prefix().baked_argument_count(), 0);
        assert_eq!(
            subject.issue(),
            SourceCallbackArityIssue::TooFew {
                supplied: 3,
                expected_minimum: 4
            }
        );
        assert_eq!(selection.captured_argument_count().unwrap().minimum, 1);
        assert_eq!(
            subject.declarations()[0].name().slot().simple.as_bytes(),
            b"target"
        );
        assert_eq!(
            selection
                .original()
                .target()
                .unwrap()
                .argument_input(0)
                .unwrap()
                .bytes(),
            b"FIXED"
        );
    }
}

#[test]
fn original_callback_alias_signature_retains_nested_and_baked_premises() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let aliases = if dialect == "jimtcl" {
            "alias inner target INNER\nalias outer inner OUTER"
        } else {
            "interp alias {} inner {} target INNER\ninterp alias {} outer {} inner OUTER"
        };
        let source = format!(
            "proc target {{a b c d}} {{}}\n{aliases}\nlsort -command {{outer BAKED}} {{2 1}}"
        );
        let analysis = Analyser::new().analyse(&source, dialect);
        let selection = sorting_signature_lookup(&analysis);
        let subject =
            SourceCallbackAritySubject::from_source_lookup(Arc::clone(selection), &[]).unwrap();
        assert_eq!(subject.prefix().baked_argument_count(), 1);
        assert_eq!(
            subject.prefix().appended_arity(),
            Some(tcl_registry::AppendedArity::Exactly(2))
        );
        assert_eq!(selection.captured_argument_count().unwrap().minimum, 2);
        assert_eq!(
            subject.argument_counts(),
            &SourceCallbackArgumentCounts::Finite(vec![5])
        );
        let target = selection.original().target().unwrap();
        assert_eq!(target.argument_input(0).unwrap().bytes(), b"INNER");
        assert_eq!(target.argument_input(1).unwrap().bytes(), b"OUTER");
        assert_eq!(target.lineage().len(), 2);
        assert!(target.obligations().contains(&tcl_compiler::command_binding::SourceCommandTransitionObligation::OriginalCallbackTargetApplicability));
    }
}

#[test]
fn original_callback_alias_signature_keeps_alias_move_and_target_replacement() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    for tail in [
        "rename cb moved_cb\nlsort -command moved_cb {2 1}",
        "rename target moved_target\nproc target {a b c d} {}\nlsort -command cb {2 1}",
    ] {
        let source =
            format!("proc target {{a b c d}} {{}}\ninterp alias {{}} cb {{}} target FIXED\n{tail}");
        let analysis = Analyser::new().analyse(&source, "tcl9.0");
        let selection = sorting_signature_lookup(&analysis);
        let subject =
            SourceCallbackAritySubject::from_source_lookup(Arc::clone(selection), &[]).unwrap();
        assert_eq!(
            subject.argument_counts(),
            &SourceCallbackArgumentCounts::Finite(vec![3])
        );
        let expected = if tail.starts_with("rename target") {
            source.rfind("proc target").unwrap()
        } else {
            0
        };
        assert_eq!(
            subject.declarations()[0].declaration_offset(),
            u32::try_from(expected).unwrap()
        );
        assert_eq!(
            subject.declarations()[0].name().slot().simple.as_bytes(),
            b"target"
        );
    }
}

#[test]
fn original_callback_source_barriers_cannot_resurrect_project_headers() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    for (prefix, tail) in [
        (
            "proc cb {a b c d} {}",
            "rename cb {}\nlsort -command cb {2 1}",
        ),
        (
            "proc target {a b c d} {}\ninterp alias {} cb {} target FIXED",
            "rename target moved_target\nlsort -command cb {2 1}",
        ),
        (
            "proc target {a b c d} {}\ninterp alias {} cb {} target FIXED",
            "rename target {}\nlsort -command cb {2 1}",
        ),
        (
            "proc target {a b c d} {}\ninterp alias {} cb {} target FIXED",
            "rename target {}\ninterp alias {} target {} cb\nlsort -command cb {2 1}",
        ),
    ] {
        let source = format!("{prefix}\n{tail}");
        let mut analyser = Analyser::new();
        let analysis = analyser.analyse(&source, "tcl9.0");
        let headers = ItemTree::from_analysis(&analysis, &analyser.ensemble_namespaces)
            .sigs()
            .into_iter()
            .filter_map(|sig| sig.original_declaration)
            .collect::<Vec<_>>();
        let selection = sorting_signature_lookup(&analysis);
        assert_eq!(selection.original().refusal(), Some(tcl_compiler::command_binding::OriginalSourceCallbackProcedureRefusal::KnownSourceBarrier), "{source}");
        assert!(!selection.original().permits_external_signature_lookup());
        assert!(
            SourceCallbackAritySubject::from_source_lookup(Arc::clone(selection), &headers)
                .is_none()
        );
    }
}
#[test]
fn original_callback_signature_lookup_requires_its_complete_source_input() {
    crate::install_surfaces();
    // naming.source.original-callback-procedure-target
    // docs/design/analysis/name-resolution-proofs/source-original-callback-procedure-target.md
    let source =
        "proc target {a b c d} {}\ninterp alias {} cb {} target FIXED\nlsort -command cb {2 1}";
    let analysis = Analyser::new().analyse(source, "tcl9.0");
    let selection = sorting_signature_lookup(&analysis);
    let prefix = Arc::new(selection.prefix().clone());
    let original = Arc::new(selection.original().clone());
    assert!(
        SourceCallbackSignatureLookup::from_original_lookup(
            &analysis,
            Arc::clone(&prefix),
            Arc::clone(&original)
        )
        .is_some()
    );
    let changed = Analyser::new().analyse(&format!("{source}\n"), "tcl9.0");
    assert!(
        SourceCallbackSignatureLookup::from_original_lookup(
            &changed,
            Arc::clone(&prefix),
            Arc::clone(&original)
        )
        .is_none()
    );
    let other_dialect = Analyser::new().analyse(source, "tcl8.6");
    assert!(
        SourceCallbackSignatureLookup::from_original_lookup(&other_dialect, prefix, original)
            .is_none()
    );
}
