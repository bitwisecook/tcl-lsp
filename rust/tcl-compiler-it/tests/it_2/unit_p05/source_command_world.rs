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
use tcl_compiler::command_binding::SourceCommandBindings;

use tcl_core_types::ByteCommandSlot;

use tcl_syntax::naming::NamePolicyProtocol;

use tcl_compiler::command_binding::*;
use tcl_core_types::ByteNamespacePath;
use tcl_core_types::NameBytes;

fn analyse(source: &str, version: tcl_dialect::TclVersion) -> SourceCommandBindings {
    analyse_with_compilation(
        source,
        version,
        tcl_compiler::environment_ingress::authoring_native_compilation(),
    )
}

fn analyse_with_compilation(
    source: &str,
    version: tcl_dialect::TclVersion,
    compilation: tcl_registry::native_compilation::NativeCompilationContext,
) -> SourceCommandBindings {
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let registry = tcl_registry::model::ingress::static_context_for(match version {
        tcl_dialect::TclVersion::V8_4 => "tcl8.4",
        tcl_dialect::TclVersion::V8_5 => "tcl8.5",
        tcl_dialect::TclVersion::V8_6 => "tcl8.6",
        tcl_dialect::TclVersion::V9_0 => "tcl9.0",
        tcl_dialect::TclVersion::V9_1 => "tcl9.1",
    })
    .commands();
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: compilation,
            ..tcl_compiler::command_binding::SourceAnalysisOptions::default()
        },
    )
}

fn slot(namespace: &[&[u8]], simple: &[u8]) -> ByteCommandSlot {
    ByteCommandSlot {
        namespace: ByteNamespacePath::from_segments(namespace.iter().copied()),
        simple: NameBytes::from(simple),
    }
}

#[test]
fn original_opaque_procedure_completion_and_body_keep_distinct_allocations() {
    crate::install_surfaces();
    // Implementation contract: naming.command.original-completed-cell-occupancy
    // docs/design/analysis/name-resolution-proofs/command-original-completed-cell-occupancy.md
    let source = r"proc P\uD800 {} {}; proc P\uD801 {} {}; P\uD800";
    for version in tcl_dialect::TclVersion::ALL {
        let bindings = analyse(source, version);
        let world = bindings
            .original_completed_command_world()
            .unwrap_or_else(|| {
                panic!(
                    "{}: opaque installed procedure and body",
                    version.dialect_profile_name()
                )
            });
        let procedures = world
            .declarations()
            .filter(|entry| entry.kind() == OriginalCommandPublicationKind::Procedure)
            .collect::<Vec<_>>();
        assert_eq!(procedures.len(), 2, "{}", version.dialect_profile_name());
        assert_ne!(procedures[0].slot(), procedures[1].slot());
        let point = bindings.invocation_at_source(
            "",
            u32::try_from(source.rfind(r"P\uD800").unwrap()).unwrap(),
        );
        let reference = point
            .original_evaluated_command_reference()
            .unwrap_or_else(|| {
                panic!("{}: opaque call allocation", version.dialect_profile_name())
            });
        assert_eq!(reference.original_slot(), Some(procedures[0].slot()));
        assert!(
            analyse(r"proc P\uD800 {{arg default extra}} {}", version)
                .original_completed_command_world()
                .is_none()
        );
    }
}

#[test]
fn original_completed_occupancy_keeps_baseline_source_and_unknown_holders_separate() {
    crate::install_surfaces();
    // Implementation contract: naming.command.original-completed-cell-occupancy
    // docs/design/analysis/name-resolution-proofs/command-original-completed-cell-occupancy.md
    for version in tcl_dialect::TclVersion::ALL {
        let policy = NamePolicyProtocol::authored_tcl(version);
        let world = analyse("", version)
            .original_completed_command_world()
            .unwrap();
        assert_eq!(
            world.command_slot_occupied(&slot(&[], b"proc"), policy),
            Some(true)
        );
        assert_eq!(
            world.command_slot_occupied(&slot(&[], b"missing"), policy),
            Some(false)
        );
        assert_eq!(
            world.command_slot_occupied(&slot(&[b"Missing"], b"p"), policy),
            None
        );
        let other = if version == tcl_dialect::TclVersion::V8_4 {
            tcl_dialect::TclVersion::V8_5
        } else {
            tcl_dialect::TclVersion::V8_4
        };
        assert_eq!(
            world.command_slot_occupied(
                &slot(&[], b"proc"),
                NamePolicyProtocol::authored_tcl(other)
            ),
            None
        );
        let world = analyse(r"proc P\uD800 {} {}; rename P\uD800 Q\uD801", version)
            .original_completed_command_world()
            .unwrap_or_else(|| panic!("{}: opaque procedure move", version.dialect_profile_name()));
        assert_eq!(
            world.command_slot_occupied(&slot(&[], b"P\xed\xa0\x80"), policy),
            Some(false)
        );
        assert_eq!(
            world.command_slot_occupied(&slot(&[], b"Q\xed\xa0\x81"), policy),
            Some(true)
        );
        assert!(
            analyse("proc P {} {}; eval $unknown", version)
                .original_completed_command_world()
                .is_none()
        );
    }
}

#[test]
fn original_opaque_jim_callable_name_does_not_gate_ascii_static_capture() {
    crate::install_surfaces();
    // Implementation contract: naming.procedure.original-jim-static-list-capture-inputs
    // docs/design/analysis/name-resolution-proofs/procedure-original-jim-static-list-capture-inputs.md
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let point = tcl_dialect::model::DialectPoint::of_dialect_name(Some("jim")).unwrap();
    let dialect = tcl_native_model::InvocationDialect::of_point(point);
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    let analyse = |source: &str| {
        tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
            source,
            config,
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: Some(dialect),
                ..Default::default()
            },
        )
    };
    let bindings = analyse(r"proc P\uD800 {} {{counter 1}} {}; proc P\uD801 {} {{counter 2}} {}");
    let world = bindings
        .original_completed_command_world()
        .expect("exact installed callable allocation owns statics independent of reporting name");
    let declarations = world
        .declarations()
        .filter(|declaration| declaration.kind() == OriginalCommandPublicationKind::Procedure)
        .collect::<Vec<_>>();
    assert_eq!(declarations.len(), 2);
    assert_ne!(declarations[0].slot(), declarations[1].slot());
    assert!(
        declarations
            .iter()
            .all(|declaration| declaration.definition().is_some())
    );
    assert!(
        analyse(r"proc P\uD800 {} {counter &counter} {}")
            .original_completed_command_world()
            .is_none()
    );
}

#[test]
fn original_simple_procedure_installs_before_following_command() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let source = "proc p {} {}; set checkpoint READY; p";
        let bindings = analyse(source, version);
        let point = bindings
            .invocation_at_source("", u32::try_from(source.rfind("; p").unwrap() + 2).unwrap());
        let reference = point
            .original_evaluated_command_reference()
            .expect("original procedure is installed in the actual following lookup state");
        assert_eq!(reference.original_slot(), Some(&slot(&[], b"p")));
        assert_eq!(reference.definition().unwrap().allocation().site.offset, 0);
    }
}

#[test]
fn original_alias_prefix_inputs_follow_actual_allocations_and_held_values() {
    crate::install_surfaces();
    // Implementation contract: naming.alias.captured-prefix-allocation-contract
    // docs/design/analysis/name-resolution-proofs/alias-captured-prefix-allocation-contract.md
    for version in tcl_dialect::TclVersion::ALL {
        let source = "set name first; interp alias {} inner {} set $name; interp alias {} outer {} inner; set name second; outer VALUE; set checkpoint $first";
        let bindings = analyse(source, version);
        let offset = u32::try_from(source.find("outer VALUE").unwrap()).unwrap();
        let point = bindings.invocation_at_source("outer", offset);
        let target = point
            .proved_handler_target()
            .expect("one current alias implementation chain");
        let inputs = target
            .original_prepended_name_inputs()
            .expect("captured producer survives a known later cell write");
        assert_eq!(
            inputs
                .iter()
                .map(tcl_compiler::signature_scan::scope::SignatureSourceNameInput::bytes)
                .collect::<Vec<_>>(),
            vec![b"first".as_slice()]
        );
        assert!(
            inputs[0].original_word_key().is_none(),
            "a captured read is not a written call operand"
        );
        let last = bindings.invocation_at_source(
            "set",
            u32::try_from(source.rfind("set checkpoint").unwrap()).unwrap(),
        );
        assert_eq!(
            last.evaluated_written_argument_value(2),
            Some("VALUE"),
            "the captured input reaches the actual Set operand owner"
        );
        let replaced = "interp alias {} write {} set first; interp alias {} write {} set second; write VALUE; set checkpoint $second";
        let bindings = analyse(replaced, version);
        let point = bindings.invocation_at_source(
            "write",
            u32::try_from(replaced.find("write VALUE").unwrap()).unwrap(),
        );
        let target = point
            .proved_handler_target()
            .expect("replacement has its own current allocation");
        assert_eq!(
            target.original_prepended_name_inputs().unwrap()[0].bytes(),
            b"second"
        );
    }
}

#[test]
fn completed_original_publications_follow_moves_and_namespace_lifetimes() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let bindings = analyse(
            "proc P {} {}; rename P Q; namespace eval N {proc p {} {}}",
            version,
        );
        let world = bindings
            .original_completed_command_world()
            .expect("closed genuine Normal root");
        let policy = NamePolicyProtocol::authored_tcl(version);
        assert!(world.declaration_at(&slot(&[], b"P"), policy).is_none());
        let moved = world
            .declaration_at(&slot(&[], b"Q"), policy)
            .expect("retained original move");
        assert_eq!(moved.kind(), OriginalCommandPublicationKind::Procedure);
        assert!(
            moved.definition().is_some(),
            "emitted implementation allocation joins independently"
        );
        assert!(world.declaration_at(&slot(&[b"N"], b"p"), policy).is_some());
        let deleted = analyse(
            "namespace eval N {proc p {} {}}; namespace delete N; namespace eval N {}",
            version,
        );
        assert!(
            deleted
                .original_completed_command_world()
                .expect("completed delete and fresh empty namespace")
                .declaration_at(&slot(&[b"N"], b"p"), policy)
                .is_none()
        );
    }
}

#[test]
fn completed_world_requires_normal_root_and_closed_mutations() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        for source in [
            "proc P {} {}; error BOOM",
            "proc P {} {}; eval $unknown",
            "proc P {} {}; rename $unknown Q",
        ] {
            assert!(
                analyse(source, version)
                    .original_completed_command_world()
                    .is_none(),
                "{version:?}: {source}"
            );
        }
        let bindings = analyse("proc rename args {}; proc P {} {}; rename P Q", version);
        let world = bindings
            .original_completed_command_world()
            .expect("source replacement body completes normally");
        let policy = NamePolicyProtocol::authored_tcl(version);
        assert!(world.declaration_at(&slot(&[], b"P"), policy).is_some());
        assert!(
            world.declaration_at(&slot(&[], b"Q"), policy).is_none(),
            "replaced Registry worker cannot donate a move"
        );
    }
}

#[test]
fn original_qualified_forget_joins_current_origin_after_source_and_alias_moves() {
    crate::install_surfaces();
    // Implementation contract: naming.namespace.original-qualified-forget-publications
    // docs/design/analysis/name-resolution-proofs/namespace-original-qualified-forget-publications.md
    let source = r"rename auto_import savedPrelude; namespace eval A {proc p\uD800 {} {}; proc p\uD801 {} {}; namespace export p*}; namespace eval B {namespace import ::A::*; rename p\uD800 alias\uD800}; rename ::A::p\uD800 ::A::q\uD800; namespace eval B {namespace forget ::A::p*}";
    for version in tcl_dialect::TclVersion::ALL {
        let bindings = analyse(source, version);
        let world = bindings
            .original_completed_command_world()
            .unwrap_or_else(|| panic!("{}", version.dialect_profile_name()));
        let policy = NamePolicyProtocol::authored_tcl(version);
        let retained = world
            .declaration_at(&slot(&[b"B"], b"alias\xed\xa0\x80"), policy)
            .unwrap();
        let origin = world
            .declaration_at(&slot(&[b"A"], b"q\xed\xa0\x80"), policy)
            .unwrap();
        assert_eq!(retained.kind(), OriginalCommandPublicationKind::Imported);
        assert_eq!(retained.imported_origin(), Some(origin.declaration_site()));
        assert_eq!(retained.definition(), origin.definition());
        assert!(
            world
                .declaration_at(&slot(&[b"B"], b"p\xed\xa0\x81"), policy)
                .is_none()
        );
        assert!(
            world
                .declaration_at(&slot(&[b"A"], b"p\xed\xa0\x81"), policy)
                .is_some()
        );
    }
}

#[test]
fn original_namespace_world_requires_the_explicit_source_compilation_mode() {
    crate::install_surfaces();
    // Implementation contract: naming.namespace.original-qualified-forget-publications
    // docs/design/analysis/name-resolution-proofs/namespace-original-qualified-forget-publications.md
    for version in tcl_dialect::TclVersion::ALL {
        let bindings = analyse_with_compilation(
            "namespace eval N {proc p {} {}}",
            version,
            tcl_registry::native_compilation::NativeCompilationContext::default(),
        );
        assert!(
            bindings.original_completed_command_world().is_none(),
            "{version:?}"
        );
    }
}

#[test]
fn original_namespace_import_keeps_the_source_declaration_allocation() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let bindings = analyse(
            "rename auto_import savedPrelude; namespace eval A {proc p {} {}; namespace export p}; namespace eval B {namespace import ::A::p}",
            version,
        );
        let world = bindings
            .original_completed_command_world()
            .expect("closed original namespace operations");
        let policy = NamePolicyProtocol::authored_tcl(version);
        let origin = world
            .declaration_at(&slot(&[b"A"], b"p"), policy)
            .expect("source declaration");
        let imported = world
            .declaration_at(&slot(&[b"B"], b"p"), policy)
            .expect("exact original import");
        assert_eq!(imported.kind(), OriginalCommandPublicationKind::Imported);
        assert_eq!(imported.imported_origin(), Some(origin.declaration_site()));
        assert_eq!(imported.definition(), origin.definition());
    }
}

#[test]
fn original_class_instance_roster_includes_builtin_and_distinct_source_names() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-source-instance-method-roster
    // docs/design/analysis/name-resolution-proofs/tcloo-original-source-instance-method-roster.md
    for version in [
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let source = r"oo::class create C {method m\uD800 {} {return OLD}; method m\uD800 {} {}}";
        let bindings = analyse(source, version);
        let world = bindings
            .original_completed_command_world()
            .expect("closed source factory");
        let publication = world
            .declaration_at(&slot(&[], b"C"), NamePolicyProtocol::authored_tcl(version))
            .unwrap();
        let class = publication.definition().expect("genuine class declaration");
        let roster = world
            .class_instance_method_roster(class)
            .expect("closed own source inventory");
        assert_eq!(roster.class_definition(), class);
        assert_eq!(roster.publication(), publication);
        assert!(
            roster.contains(b"destroy"),
            "selected builtin blocks a new member"
        );
        assert!(roster.contains(b"m\xed\xa0\x80"));
        assert!(!roster.contains(b"m\xed\xa0\x81"));
        assert!(roster.default_exported(b"m\xed\xa0\x80"));
        assert!(!roster.default_exported(b"Upper"));
        assert!(!roster.default_exported(b"\xed\xa0\x80"));
        assert!(roster.names().any(|name| name.as_bytes() == b"destroy"));
        let foreign = analyse("oo::class create C {}", version)
            .original_completed_command_world()
            .unwrap();
        assert!(foreign.class_instance_method_roster(class).is_none());
    }
}
