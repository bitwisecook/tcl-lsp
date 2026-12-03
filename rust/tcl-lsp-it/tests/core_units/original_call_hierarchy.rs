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

use tcl_compiler::analyser::Analyser;
use tcl_lexer::LineIndex;
use tcl_lsp_core::original_call_hierarchy::{
    OriginalCallDocument, incoming, outgoing, prepare, references,
};
use tcl_lsp_core::original_declaration::{
    self, OriginalDeclarationIdentity, OriginalDeclarationRole,
};

#[test]
fn original_own_object_calls_and_references_keep_the_canonical_object_worker() {
    super::install_surfaces();
    // Implementation contract: naming.editor.original-own-object-member-navigation
    // docs/design/analysis/name-resolution-proofs/original-own-object-member-navigation.md
    let source = r"oo::class create C {method p\uD800 {} {}}; C create object; oo::objdefine object method p\uD800 {} {}; object p\uD800";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    analysis.all_classes.clear();
    let documents = [OriginalCallDocument {
        uri: "file:///a.tcl",
        source,
        analysis: &analysis,
    }];
    let offset = u32::try_from(source.rfind(r"p\uD800").unwrap()).unwrap();
    let position = LineIndex::new(source).position_at_utf16(offset, source);
    let prepared = prepare(
        "file:///a.tcl",
        position.line,
        position.character.get(),
        &documents,
        None,
    );
    let [prepared] = prepared.as_slice() else {
        panic!("one actual own method");
    };
    let identity = prepared.identity.as_ref().unwrap();
    assert!(identity.class_metadata(&analysis).is_none());
    assert_eq!(incoming(identity, &documents, None).len(), 1);
    assert_eq!(references(identity, &documents, None).len(), 1);
    let changed = format!("{source} ");
    let stale = [OriginalCallDocument {
        uri: "file:///a.tcl",
        source: &changed,
        analysis: &analysis,
    }];
    assert_eq!(
        incoming(identity, &stale, None),
        [] as [(
            std::string::String,
            tcl_lsp_core::call_hierarchy::IncomingCall
        ); 0]
    );
}

#[test]
fn original_math_navigation_and_reference_edges_share_expression_allocations() {
    super::install_surfaces();
    // Implementation contract: naming.core.original-math-function-selection
    // docs/design/analysis/name-resolution-proofs/core-original-math-function-selection.md
    let source = "proc ::tcl::mathfunc::abs {argument} {return OVERRIDE}\nexpr {abs(-2)}\n";
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let mut analysis = Analyser::new().analyse(source, dialect);
        analysis.all_procs.clear();
        analysis.command_invocations.clear();
        let offset = u32::try_from(source.rfind("abs(").unwrap()).unwrap();
        let position = LineIndex::new(source).position_at_utf16(offset, source);
        let documents = [OriginalCallDocument {
            uri: "file:///functions.tcl",
            source,
            analysis: &analysis,
        }];
        let prepared = prepare(
            documents[0].uri,
            position.line,
            position.character.get(),
            &documents,
            None,
        );
        assert_eq!(prepared.len(), 1, "{dialect}");
        let identity = prepared[0].identity.as_ref().unwrap();
        let occurrence =
            tcl_ide_names::math_function_symbol::at(source, &analysis, offset).unwrap();
        assert_eq!(
            references(identity, &documents, None),
            vec![(documents[0].uri.to_owned(), occurrence.span())],
            "{dialect}"
        );
        assert_eq!(incoming(identity, &documents, None).len(), 1);
        assert_eq!(
            original_declaration::reference_spans(identity, source, &analysis, true),
            vec![occurrence.span()]
        );
        assert_eq!(
            tcl_lsp_core::definition::definition(
                source,
                position.line,
                position.character.get(),
                &analysis,
            ),
            vec![tcl_lsp_core::definition::span_to_range(
                source,
                &LineIndex::new(source),
                identity.span(),
            )]
        );
        let duplicates = [
            documents[0],
            OriginalCallDocument {
                uri: "file:///copy.tcl",
                ..documents[0]
            },
        ];
        assert_eq!(
            prepare(
                documents[0].uri,
                position.line,
                position.character.get(),
                &duplicates,
                None,
            ),
            [] as [tcl_lsp_core::call_hierarchy::CallHierarchyItem; 0]
        );
        assert_eq!(
            references(identity, &duplicates, None),
            [] as [(std::string::String, tcl_lexer::Span); 0]
        );
        assert!(tcl_ide_names::math_function_symbol::at("expr {abs(2)}", &analysis, 6).is_none());
    }
}

#[test]
fn original_call_edges_keep_opaque_declarations_and_independent_source_owners() {
    super::install_surfaces();
    // Implementation contract: naming.consumer.original-call-hierarchy
    // docs/design/analysis/name-resolution-proofs/original-call-hierarchy.md
    let source = r"proc p\uD800 {} {}; p\uD800; proc p\uD801 {} {}; p\uD801";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    analysis.all_procs.clear();
    let documents = [OriginalCallDocument {
        uri: "file:///a.tcl",
        source,
        analysis: &analysis,
    }];
    let identities =
        original_declaration::declarations(documents[0].uri, source, &analysis).unwrap();
    assert_eq!(identities.len(), 2);
    for target in &identities {
        let incoming = incoming(target, &documents, None);
        assert_eq!(incoming.len(), 1, "{incoming:?}");
        assert_eq!(incoming[0].1.from_ranges.len(), 1);
        assert_eq!(
            incoming[0].1.from.identity.as_ref().unwrap().role(),
            OriginalDeclarationRole::Document
        );
        assert_eq!(references(target, &documents, None).len(), 1);
    }
    let stale = [OriginalCallDocument {
        uri: documents[0].uri,
        source: "proc changed {} {}",
        analysis: &analysis,
    }];
    assert_eq!(
        incoming(&identities[0], &stale, None),
        [] as [(
            std::string::String,
            tcl_lsp_core::call_hierarchy::IncomingCall
        ); 0]
    );
    let foreign_owner = [OriginalCallDocument {
        uri: "file:///copy.tcl",
        source,
        analysis: &analysis,
    }];
    assert_eq!(
        outgoing(&identities[0], &foreign_owner, None),
        [] as [(
            std::string::String,
            tcl_lsp_core::call_hierarchy::OutgoingCall
        ); 0]
    );
    analysis
        .command_invocations
        .iter_mut()
        .for_each(|invocation| invocation.original_lookup = None);
    let missing = [OriginalCallDocument {
        uri: "file:///a.tcl",
        source,
        analysis: &analysis,
    }];
    assert_eq!(
        incoming(&identities[0], &missing, None),
        [] as [(
            std::string::String,
            tcl_lsp_core::call_hierarchy::IncomingCall
        ); 0]
    );
}

#[test]
fn original_call_ranges_follow_lsp_lone_cr_positions_after_exact_selection() {
    super::install_surfaces();
    let source = "proc target {} {};\rtarget";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let documents = [OriginalCallDocument {
        uri: "file:///calls.tcl",
        source,
        analysis: &analysis,
    }];
    let selected = prepare(documents[0].uri, 1, 0, &documents, None);
    assert_eq!(selected.len(), 1);
    let identity = selected[0].identity.as_ref().unwrap();
    let incoming = incoming(identity, &documents, None);
    assert_eq!(incoming.len(), 1);
    assert_eq!(incoming[0].1.from_ranges[0].start_line, 1);
    assert_eq!(incoming[0].1.from_ranges[0].end_line, 1);
}

#[test]
fn original_call_prepare_requires_written_head_and_strict_current_position() {
    super::install_surfaces();
    let source = "proc target {value} {}; target target";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let documents = [OriginalCallDocument {
        uri: "file:///calls.tcl",
        source,
        analysis: &analysis,
    }];
    let head = u32::try_from(source.find("target target").unwrap()).unwrap();
    assert_eq!(
        prepare(documents[0].uri, 0, head, &documents, None).len(),
        1
    );
    let argument = u32::try_from(source.rfind("target").unwrap()).unwrap();
    assert_eq!(
        prepare(documents[0].uri, 0, argument, &documents, None),
        [] as [tcl_lsp_core::call_hierarchy::CallHierarchyItem; 0]
    );
    assert_eq!(
        prepare(documents[0].uri, u32::MAX, 0, &documents, None),
        [] as [tcl_lsp_core::call_hierarchy::CallHierarchyItem; 0]
    );
    let stale = [OriginalCallDocument {
        source: "proc changed {} {}",
        ..documents[0]
    }];
    assert_eq!(
        prepare(documents[0].uri, 0, head, &stale, None),
        [] as [tcl_lsp_core::call_hierarchy::CallHierarchyItem; 0]
    );
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    let missing = [OriginalCallDocument {
        analysis: &missing,
        ..documents[0]
    }];
    assert_eq!(
        prepare(documents[0].uri, 0, head, &missing, None),
        [] as [tcl_lsp_core::call_hierarchy::CallHierarchyItem; 0]
    );
}

#[test]
fn original_call_fallback_does_not_restore_deleted_or_unknown_occupied_headers() {
    super::install_surfaces();
    for source in [
        "proc ::target args {}; rename ::target {}; proc caller {} {::target value}",
        // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
        "set ::auto_index(mystery) {source lib.tcl}; proc ::target args {}; proc caller {} {mystery; ::target value}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let documents = [OriginalCallDocument {
            uri: "file:///caller.tcl",
            source,
            analysis: &analysis,
        }];
        let invocation = call(&analysis, source, "::target value");
        assert!(invocation.resolved_command_reference.is_none(), "{source}");
        let lookup = invocation.original_lookup.as_ref().unwrap();
        let geometric = lookup
            .matching_publications(
                analysis
                    .original_procedure_declarations()
                    .map(|row| (row.name(), row.declaration_site().clone())),
            )
            .unwrap();
        assert!(
            !geometric.is_empty(),
            "the old geometric fallback could nominate this header: {source}"
        );
        let target = analysis
            .original_procedure_declarations()
            .find(|row| row.name().slot().simple.as_bytes() == b"target")
            .unwrap();
        let identity =
            OriginalDeclarationIdentity::for_procedure(documents[0].uri, source, &analysis, target)
                .unwrap();
        assert!(incoming(&identity, &documents, None).is_empty(), "{source}");
        assert!(
            references(&identity, &documents, None).is_empty(),
            "{source}"
        );
    }
}

fn call<'a>(
    analysis: &'a tcl_compiler::analyser::AnalysisResult,
    source: &str,
    written: &str,
) -> &'a tcl_compiler::signature_scan::types::SignatureCommandInvocation {
    let offset = u32::try_from(source.rfind(written).unwrap()).unwrap();
    analysis
        .command_invocations
        .iter()
        .find(|invocation| invocation.range.start() == offset)
        .unwrap()
}

#[test]
fn external_root_header_preserves_occupants_deletions_and_unknowns() {
    super::install_surfaces();
    for (source, provider_source) in [
        ("list retained", "proc list args {}"),
        (
            "interp alias {} shared_helper {} list; shared_helper retained",
            "proc shared_helper args {}",
        ),
        (
            "proc shared_helper args {}; rename shared_helper {}; shared_helper retained",
            "proc shared_helper args {}",
        ),
        (
            // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
            "set ::auto_index(mystery) {source lib.tcl}; mystery; shared_helper retained",
            "proc shared_helper args {}",
        ),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let provider = Analyser::new().analyse(provider_source, "tcl8.6");
        let documents = [
            OriginalCallDocument {
                uri: "file:///main.tcl",
                source,
                analysis: &analysis,
            },
            OriginalCallDocument {
                uri: "file:///lib.tcl",
                source: provider_source,
                analysis: &provider,
            },
        ];
        let invocation = analysis.command_invocations.last().unwrap();
        let position =
            LineIndex::new_lsp(source).position_at_utf16(invocation.range.start(), source);
        assert!(
            prepare(
                documents[0].uri,
                position.line,
                position.character.get(),
                &documents,
                None
            )
            .is_empty(),
            "{source}"
        );
    }
    let source = "shared_helper retained; proc shared_helper args {}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let documents = [OriginalCallDocument {
        uri: "file:///main.tcl",
        source,
        analysis: &analysis,
    }];
    assert_eq!(
        prepare(documents[0].uri, 0, 0, &documents, None),
        [] as [tcl_lsp_core::call_hierarchy::CallHierarchyItem; 0]
    );
}

#[test]
fn original_call_fallback_uses_genuine_positioned_source_advice_for_deferred_headers() {
    super::install_surfaces();
    let source = "proc caller {} {target value}";
    let provider_source = "proc target {value} {}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let provider = Analyser::new().analyse(provider_source, "tcl8.6");
    let documents = [
        OriginalCallDocument {
            uri: "file:///caller.tcl",
            source,
            analysis: &analysis,
        },
        OriginalCallDocument {
            uri: "file:///target.tcl",
            source: provider_source,
            analysis: &provider,
        },
    ];
    let offset = u32::try_from(source.find("target value").unwrap()).unwrap();
    let selected = prepare(documents[0].uri, 0, offset, &documents, None);
    assert_eq!(selected.len(), 1);
    let identity = selected[0].identity.as_ref().unwrap();
    assert_eq!(identity.uri(), documents[1].uri);
    assert_eq!(identity.input().unwrap().bytes(), b"target");
}

#[test]
fn original_call_reference_keeps_local_alias_target_and_builtin_occupancy_terminal() {
    super::install_surfaces();
    for (source, header, selected) in [
        (
            "proc local args {}; interp alias {} forwarded {} local; forwarded value",
            "proc forwarded args {}",
            Some(b"local".as_slice()),
        ),
        (
            "proc target args {}; target value",
            "proc target args {}",
            Some(b"target".as_slice()),
        ),
        ("puts value", "proc puts args {}", None),
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let provider = Analyser::new().analyse(header, "tcl8.6");
        let documents = [
            OriginalCallDocument {
                uri: "file:///caller.tcl",
                source,
                analysis: &analysis,
            },
            OriginalCallDocument {
                uri: "file:///foreign.tcl",
                source: header,
                analysis: &provider,
            },
        ];
        let offset = analysis.command_invocations.last().unwrap().range.start();
        let position = LineIndex::new_lsp(source).position_at_utf16(offset, source);
        let actual = prepare(
            documents[0].uri,
            position.line,
            position.character.get(),
            &documents,
            None,
        );
        assert_eq!(
            actual
                .first()
                .and_then(|item| item.identity.as_ref())
                .and_then(|identity| identity.input())
                .map(tcl_compiler::signature_scan::scope::SignatureSourceNameInput::bytes),
            selected,
            "{source}"
        );
        if let Some(identity) = actual.first().and_then(|item| item.identity.as_ref()) {
            assert_eq!(identity.uri(), documents[0].uri);
        }
    }
}

#[test]
fn original_root_call_reborrows_head_and_conditional_external_header() {
    super::install_surfaces();
    for (source, provider_source) in [
        ("shared_helper\n", "proc shared_helper {} {}\n"),
        ("shared_helper retained\n", "proc shared_helper args {}\n"),
    ] {
        let provider = Analyser::new().analyse(provider_source, "tcl8.6");
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let documents = [
            OriginalCallDocument {
                uri: "file:///main.tcl",
                source,
                analysis: &analysis,
            },
            OriginalCallDocument {
                uri: "file:///lib.tcl",
                source: provider_source,
                analysis: &provider,
            },
        ];
        let selected = prepare(documents[0].uri, 0, 0, &documents, None);
        assert_eq!(selected.len(), 1, "{source}");
        let identity = selected[0].identity.as_ref().unwrap();
        assert_eq!(identity.uri(), documents[1].uri);
        assert!(identity.is_current(documents[1].uri, provider_source, &provider));
        assert_eq!(identity.input().unwrap().bytes(), b"shared_helper");
        let duplicates = [
            documents[0],
            documents[1],
            OriginalCallDocument {
                uri: "file:///other-lib.tcl",
                ..documents[1]
            },
        ];
        assert_eq!(
            prepare(documents[0].uri, 0, 0, &duplicates, None),
            [] as [tcl_lsp_core::call_hierarchy::CallHierarchyItem; 0]
        );
        let stale = [
            documents[0],
            OriginalCallDocument {
                source: "proc changed args {}\n",
                ..documents[1]
            },
        ];
        assert_eq!(
            prepare(documents[0].uri, 0, 0, &stale, None),
            [] as [tcl_lsp_core::call_hierarchy::CallHierarchyItem; 0]
        );
    }
}
