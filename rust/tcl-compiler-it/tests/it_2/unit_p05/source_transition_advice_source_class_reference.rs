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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_class_reference.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;

use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::command_binding::*;
use tcl_compiler::registry_invocation::source_structure::source_class_declaration_at;
use tcl_compiler::registry_invocation::source_structure::source_class_reference_at;
use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;

fn at(source: &str, marker: &str) -> u32 {
    u32::try_from(source.find(marker).unwrap()).unwrap()
}
fn child_at(source: &str, offset: u32, ordinal: usize, child: usize) -> SignatureSourceNameInput {
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    let config = LexerConfig::for_file_grammar(profile.grammar);
    let image = SourceImage::document(source);
    let plan = tcl_lexer::native_script_words_in(
        image.clone(),
        tcl_lexer::Span::new(offset, u32::try_from(source.len()).unwrap()),
        config,
    )
    .unwrap();
    let word = &plan.commands[0].words[ordinal];
    let policy = tcl_native_model::InvocationDialect::of_profile(profile)
        .authored_name_policy()
        .unwrap();
    SignatureSourceNameInput::OriginalWord(
        tcl_names::word::SignatureSourceNameKey::from_original_native_word(
            word,
            tcl_syntax::word_rules::WordValueRules::from_config(&config),
            policy,
        )
        .unwrap(),
    )
    .original_list_elements()
    .unwrap()[child]
        .clone()
}

#[test]
fn original_class_reference_keeps_genuine_base_list_children_and_current_moves() {
    crate::install_surfaces();
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    let source = "class Base {}; rename Base Held; unavailable; class Child {Held} {}";
    let analysis = Analyser::new().analyse(source, "jim");
    let offset = at(source, "class Child");
    let child = child_at(source, offset, 2, 0);
    let receipt = source_class_reference_at(source, &analysis, offset, &child).unwrap();
    assert_eq!(receipt.name_input().bytes(), b"Held");
    assert_eq!(receipt.class_declaration().name_input().bytes(), b"Base");
    assert_eq!(
        receipt.class_declaration().source_slot().simple.as_bytes(),
        b"Held"
    );
    assert_eq!(
        receipt
            .class_declaration()
            .source_class(&analysis)
            .unwrap()
            .name_input()
            .bytes(),
        b"Base"
    );
    assert!(receipt.procedure_declaration().is_none());
    assert!(
        receipt
            .obligations()
            .contains(&SourceCommandTransitionObligation::UnknownEarlierMutation)
    );
    assert_eq!(receipt.consumer().site().offset, offset);
    assert!(
        source_class_reference_at(
            &source.replace("Held}", "Other}"),
            &analysis,
            offset,
            &child
        )
        .is_none()
    );
}
#[test]
fn original_class_reference_keeps_earlier_procedure_producer_separate_from_factory() {
    crate::install_surfaces();
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    let source = "proc {C before} {} {}; class C {}; proc {C after} {} {}";
    let analysis = Analyser::new().analyse(source, "jim");
    let factory_at = at(source, "class C");
    let before = child_at(source, 0, 1, 0);
    let adopted = source_class_reference_at(source, &analysis, factory_at, &before).unwrap();
    assert_eq!(adopted.consumer().site().offset, factory_at);
    assert_eq!(adopted.procedure_declaration().unwrap().site().offset, 0);
    assert_eq!(adopted.procedure_name_input().unwrap().bytes(), b"C before");
    assert!(adopted.producer_namespace().is_root());
    let after_at = at(source, "proc {C after}");
    let after = child_at(source, after_at, 1, 0);
    let current = source_class_reference_at(source, &analysis, after_at, &after).unwrap();
    assert_eq!(
        current.procedure_declaration().unwrap().site().offset,
        after_at
    );
    assert_eq!(current.class_declaration(), adopted.class_declaration());
    assert!(source_class_reference_at(source, &analysis, after_at, &before).is_none());
    assert_eq!(
        source_class_declaration_at(source, &analysis, factory_at).unwrap(),
        *adopted.class_declaration()
    );
}
#[test]
fn original_class_reference_refuses_alias_objects_known_shadow_delete_and_moved_proc_adoption() {
    crate::install_surfaces();
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    for source in [
        "class Base {}; interp alias {} Alias {} Base; class Child {Alias} {}",
        "class Base {}; rename Base {}; class Child {Base} {}",
        "class Base {}; proc Base args {}; class Child {Base} {}",
    ] {
        let analysis = Analyser::new().analyse(source, "jim");
        let offset = at(source, "class Child");
        let child = child_at(source, offset, 2, 0);
        assert!(
            source_class_reference_at(source, &analysis, offset, &child).is_none(),
            "{source}"
        );
    }
    let source = "proc {C before} {} {}; rename {C before} held; class C {}";
    let analysis = Analyser::new().analyse(source, "jim");
    assert!(
        source_class_reference_at(
            source,
            &analysis,
            at(source, "class C"),
            &child_at(source, 0, 1, 0)
        )
        .is_none()
    );
}
#[test]
fn original_class_factory_initialisers_withdraw_earlier_members_and_callback_headers() {
    crate::install_surfaces();
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    // Native observation: naming.class.jim-source-factory-initialiser-replacement.
    // docs/design/analysis/name-resolution-proofs/class-jim-source-factory-initialiser-replacement.md
    // These assertions check conditional source carriers, not successful execution.
    for member in [
        "new",
        "finalize",
        "method",
        "vars",
        "classvars",
        "classname",
        "methods",
        "defaultconstructor",
        "constructor",
        "destroy",
        "get",
        "eval",
    ] {
        let source = format!(
            "proc {{C {member}}} {{a b}} {{return ORIGINAL}}; class C {{}}; lsort -command {{C {member}}} {{3 1 2}}"
        );
        let analysis = Analyser::new().analyse(&source, "jim");
        let factory_at = at(&source, "class C");
        let declaration = source_class_declaration_at(&source, &analysis, factory_at).unwrap();
        assert!(
            source_class_reference_at(&source, &analysis, factory_at, &child_at(&source, 0, 1, 0),)
                .is_none(),
            "{member}"
        );
        let class = declaration.source_class(&analysis).unwrap().metadata();
        assert!(
            !class
                .original_members
                .methods(tcl_model::class_members::MemberSide::Instance)
                .unwrap()
                .iter()
                .any(|method| method.original_name_input().bytes() == member.as_bytes()),
            "{member}"
        );
        let prefix = analysis
            .command_invocations
            .iter()
            .filter_map(|call| call.original_callback_prefix.as_deref())
            .find(|prefix| prefix.name_input().bytes() == format!("C {member}").as_bytes())
            .unwrap();
        let lookup =
            tcl_compiler::registry_invocation::source_structure::source_callback_procedure_target_at(
                &source,
                &analysis,
                at(&source, "lsort -command"),
                prefix,
            )
            .unwrap();
        assert_eq!(
            lookup.refusal(),
            Some(tcl_compiler::command_binding::OriginalSourceCallbackProcedureRefusal::KnownSourceBarrier)
        );
        assert!(!lookup.permits_external_signature_lookup());
    }
    let source = "proc {C get} {} {return OLD}; class C {}; proc {C get} {} {return CUSTOM}";
    let analysis = Analyser::new().analyse(source, "jim");
    let later_at = at(source, "proc {C get} {} {return CUSTOM}");
    let reference = source_class_reference_at(
        source,
        &analysis,
        later_at,
        &child_at(source, later_at, 1, 0),
    )
    .unwrap();
    assert_eq!(
        reference
            .source_procedure(&analysis)
            .unwrap()
            .declaration_site()
            .offset,
        later_at
    );
    assert!(
        reference
            .class_declaration()
            .source_class(&analysis)
            .unwrap()
            .metadata()
            .original_members
            .methods(tcl_model::class_members::MemberSide::Instance)
            .unwrap()
            .iter()
            .any(|method| method.original_name_input().bytes() == b"get")
    );
}

#[test]
fn original_class_factory_baseclass_replacement_keeps_exact_source_operand_condition() {
    crate::install_surfaces();
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    // naming.class.jim-source-factory-initialiser-replacement
    // docs/design/analysis/name-resolution-proofs/class-jim-source-factory-initialiser-replacement.md
    for (factory, retained) in [
        ("class C {}", true),
        ("class C {} {}", true),
        ("class C {Base} {}", false),
        ("class C $bases {}", false),
    ] {
        let source = format!("proc {{C baseclass}} {{}} {{return ORIGINAL}}; {factory}");
        let analysis = Analyser::new().analyse(&source, "jim");
        let receipt = source_class_reference_at(
            &source,
            &analysis,
            at(&source, "class C"),
            &child_at(&source, 0, 1, 0),
        );
        assert_eq!(receipt.is_some(), retained, "{factory}");
    }
}

#[test]
fn original_class_factory_initialiser_descriptor_keeps_provider_release_and_family() {
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    // Release-window assertions are Registry contracts, not native old-Jim observations.
    use tcl_dialect::model::{DialectPoint, Release};
    crate::install_surfaces();
    let source = "class C {}";
    let analysis = Analyser::new().analyse(source, "jim");
    let declaration = source_class_declaration_at(source, &analysis, 0).unwrap();
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    let grammar = declaration.grammar(&context).unwrap();
    for (release, constructor_support) in [
        (Release::JIM_0_81, false),
        (Release::JIM_0_82, true),
        (Release::JIM_0_84, true),
    ] {
        let dialect =
            tcl_native_model::InvocationDialect::of_point(DialectPoint::canonical(release));
        let descriptors = grammar
            .source_two_word_factory_initialisers(dialect)
            .unwrap();
        assert_eq!(
            descriptors.iter().any(|d| d.name == "constructor"),
            constructor_support
        );
        assert_eq!(
            descriptors.iter().any(|d| d.name == "defaultconstructor"),
            constructor_support
        );
        if let Some(constructor) = descriptors.iter().find(|d| d.name == "constructor") {
            assert_eq!(
                constructor.publication,
                tcl_syntax::naming::NativeNamePurpose::AliasPublication
            );
        }
        let base = descriptors.iter().find(|d| d.name == "baseclass").unwrap();
        assert_eq!(
            base.publication,
            tcl_syntax::naming::NativeNamePurpose::CommandPublication
        );
        assert_eq!(base.presence.replaces_source_slot(None), None);
        assert_eq!(base.presence.replaces_source_slot(Some(0)), Some(false));
        assert_eq!(base.presence.replaces_source_slot(Some(1)), Some(true));
    }
    let mut unpinned = declaration.factory().dialect();
    unpinned.core_point = None;
    assert!(
        grammar
            .source_two_word_factory_initialisers(unpinned)
            .is_none()
    );
    for version in [
        tcl_dialect::TclVersion::V8_4,
        tcl_dialect::TclVersion::V8_5,
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        assert!(
            grammar
                .source_two_word_factory_initialisers(
                    tcl_native_model::InvocationDialect::for_version(version)
                )
                .is_none()
        );
    }
    assert!(
        tcl_registry::definer::tcloo_grammar()
            .unwrap()
            .source_two_word_factory_initialisers(declaration.factory().dialect())
            .is_none()
    );
}
#[test]
fn original_class_factory_initialisers_keep_alias_and_procedure_publication_distinct() {
    crate::install_surfaces();
    // naming.source.original-class-reference
    // docs/design/analysis/name-resolution-proofs/source-original-class-reference.md
    // naming.class.jim-source-rooted-factory-initialiser-replacement
    // docs/design/analysis/name-resolution-proofs/class-jim-source-rooted-factory-initialiser-replacement.md
    // This tests conditional source barriers, not successful factory execution.
    let source = "proc {::C constructor} {} {return ORIGINAL}; class ::C {}";
    let analysis = Analyser::new().analyse(source, "jim");
    assert!(
        source_class_reference_at(
            source,
            &analysis,
            at(source, "class ::C"),
            &child_at(source, 0, 1, 0),
        )
        .is_none()
    );
    let source = "proc {::C get} {} {return ORIGINAL}; class ::C {}";
    let analysis = Analyser::new().analyse(source, "jim");
    assert!(
        source_class_reference_at(
            source,
            &analysis,
            at(source, "class ::C"),
            &child_at(source, 0, 1, 0)
        )
        .is_none()
    );
}
