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

//! Moved from `tcl-compiler/src/registry_invocation/source_structure/project_class_cards.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::AnalysisResult; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_binding::registry_invocation::source_structure::*;
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::object_types::original_project_receiver_class_in_unit;

fn receiver(
    source: &str,
    dialect: &str,
    providers: &[OriginalProjectClassCards],
) -> Option<OriginalProjectReceiverClass> {
    let analysis = Analyser::new().analyse(source, dialect);
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        analysis.body_lexer_config?,
    )
    .pop()?;
    original_project_receiver_class(source, &analysis, &command, providers)
}
fn cards(source: &str, dialect: &str) -> OriginalProjectClassCards {
    OriginalProjectClassCards::capture(&Analyser::new().analyse(source, dialect)).expect(dialect)
}

fn collection_receiver(
    source: &str,
    dialect: &str,
    providers: &[OriginalProjectClassCards],
) -> Option<OriginalProjectReceiverClass> {
    let analysis = Analyser::new().analyse(source, dialect);
    let input = analysis.resolved_input.as_ref()?;
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: analysis.resolved_registry()?,
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        input,
    );
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    )
    .pop()?;
    original_project_receiver_class_in_unit(source, &analysis, &command, providers, Some(&unit))
}

#[test]
fn project_named_instance_reports_follow_genuine_final_source_slots_and_lifetime() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        for (tail, expected) in [
            ("C create obj", Some("::obj")),
            ("C create obj; rename obj moved", Some("::moved")),
            ("C create obj; rename obj {}", None),
            ("C create obj; rename C {}", None),
            ("C create obj; unknown_effect", None),
            ("C create obj; proc obj {args} {}", None),
            ("C create obj; interp alias {} obj {} list", None),
        ] {
            let source = format!("oo::class create C {{method ping {{}} {{}}}}; {tail}");
            let owner = cards(&source, dialect);
            let rows = owner.named_instance_display_reports();
            let expected = expected
                .map(|label| (label.to_owned(), "::C".to_owned()))
                .into_iter()
                .collect::<Vec<_>>();
            assert_eq!(
                rows.iter()
                    .map(|(name, class)| (name.clone(), class.qualified_name.clone()))
                    .collect::<Vec<_>>(),
                expected,
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn project_class_display_uses_instance_side_and_inherited_visibility() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        let homonym = vec![cards(
            "oo::class create Base {method ping {} {}}; oo::class create C {superclass Base; self method ping {} {}}",
            dialect,
        )];
        assert!(
            receiver("[C new] ping", dialect, &homonym)
                .expect(dialect)
                .provides_method()
        );
        for source in [
            "oo::class create Base {method ping {} {}}; oo::class create C {superclass Base; unexport ping}",
            "oo::class create Base {method ping {} {}; unexport ping}; oo::class create C {superclass Base}",
            "oo::class create Base {private method ping {} {}}; oo::class create C {superclass Base; export ping}",
        ] {
            let providers = vec![cards(source, dialect)];
            assert!(
                receiver("[C new] ping", dialect, &providers)
                    .is_none_or(|class| !class.provides_method()),
                "{dialect}: {source}"
            );
        }
        let exported = vec![cards(
            "oo::class create Base {method ping {} {}; unexport ping}; oo::class create C {superclass Base; export ping}",
            dialect,
        )];
        assert!(
            receiver("[C new] ping", dialect, &exported)
                .expect(dialect)
                .provides_method()
        );
        let base = cards("oo::class create Base {method ping {} {}}", dialect);
        let unknown = cards("unknown_effect", dialect);
        let source = "oo::class create C {superclass Base}; [C new] ping";
        assert!(
            !receiver(source, dialect, &[base, unknown])
                .expect(dialect)
                .provides_method()
        );
    }
}

#[test]
fn project_class_inherited_display_does_not_bypass_final_non_class_occupants() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        for blocker in [
            "proc Base {args} {}",
            "interp alias {} Base {} list",
            "rename Base {}",
        ] {
            let source = format!(
                "oo::class create ::Base {{method ping {{}} {{}}}}; namespace eval ns {{oo::class create C {{superclass Base}}; {blocker}}}"
            );
            let providers = [cards(&source, dialect)];
            assert!(
                receiver("[::ns::C new] ping", dialect, &providers)
                    .is_none_or(|class| !class.provides_method()),
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn project_class_collection_keeps_original_insertion_extraction_and_unknown_contents() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        for storage in [
            "dict set values key [C new]; [dict get $values key] ping",
            "lappend values [C new]; [lindex $values 0] ping",
            "dict set values key [C new]; rename C D; [dict get $values key] ping",
        ] {
            let source = format!("oo::class create C {{method ping {{}} {{}}}}; {storage}");
            let selected = collection_receiver(&source, dialect, &[]).expect(&source);
            assert!(selected.provides_method(), "{dialect}: {source}");
            let association = selected
                .collection_source()
                .expect("original element association");
            assert!(association.has_unknown_residual());
            assert_eq!(association.elements().len(), 1);
            assert_eq!(
                association.elements()[0].construction().words[0]
                    .try_text()
                    .unwrap(),
                "C"
            );
            assert!(
                receiver(&source, dialect, &[]).is_none(),
                "missing CU cannot recover source from inferred labels"
            );
        }
        for storage in [
            "dict set values outer inner [C new]; [dict get $values outer] ping",
            "dict lappend values key [C new]; [dict get $values key] ping",
            "dict set values key UNKNOWN; [dict get $values key] ping",
            "dict set other key [C new]; [dict get $values key] ping",
        ] {
            let source = format!("oo::class create C {{method ping {{}} {{}}}}; {storage}");
            assert!(
                collection_receiver(&source, dialect, &[]).is_none(),
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn project_class_inherited_display_preserves_independent_equal_content_providers() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        let provider = "oo::class create Base {method ping {} {}}";
        let source = "oo::class create C {superclass Base}; [C new] ping";
        let a = cards(provider, dialect);
        let b = cards(provider, dialect);
        assert!(
            receiver(source, dialect, &[a, b]).is_none_or(|class| !class.provides_method()),
            "{dialect}"
        );
    }
}

#[test]
fn project_class_collection_keeps_lookup_barriers_and_final_factory_occupants() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        for suffix in [
            "rename C {}",
            "rename C {}; oo::class create C {}",
            "unknown_effect",
            "proc dict {args} {}",
        ] {
            let source = format!(
                "oo::class create C {{method ping {{}} {{}}}}; dict set values key [C new]; {suffix}; [dict get $values key] ping"
            );
            assert!(
                collection_receiver(&source, dialect, &[]).is_none(),
                "{dialect}: {source}"
            );
        }
        let library = cards("oo::class create C {method ping {} {}}", dialect);
        let source = "dict set values key [C new]; [dict get $values key] ping";
        // The foreign header can describe the construction, but its call
        // leaves a genuine earlier-mutation barrier on the getter lookup.
        assert!(
            receiver("[C new] ping", dialect, std::slice::from_ref(&library))
                .unwrap()
                .provides_method()
        );
        assert!(
            collection_receiver(source, dialect, &[library]).is_none(),
            "{dialect}"
        );
    }
}

#[test]
fn project_class_cards_do_not_use_native_report_membership_as_instance_identity() {
    crate::install_surfaces();
    let source = "oo::class create C {method ping {} {}}; C create obj";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    analysis.all_classes.clear();
    analysis.instance_classes.clear();
    analysis.created_instance_commands.clear();
    let cards = OriginalProjectClassCards::capture(&analysis).unwrap();
    assert!(
        receiver("obj ping", "tcl8.6", &[cards])
            .unwrap()
            .provides_method()
    );
    assert!(OriginalProjectClassCards::capture(&AnalysisResult::default()).is_none());
    let mut unavailable = Analyser::new().analyse(source, "tcl8.6");
    unavailable.resolved_input = None;
    assert!(OriginalProjectClassCards::capture(&unavailable).is_none());
}

#[test]
fn project_class_cards_keep_factory_member_and_named_instance_owners() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        let providers = vec![cards(
            "oo::class create ::C {method ping {} {}}; ::C create ::obj",
            dialect,
        )];
        for source in ["[::C new] ping", "::obj ping"] {
            let class = receiver(source, dialect, &providers).expect(source);
            assert_eq!(class.metadata().qualified_name, "::C");
            assert!(class.provides_method(), "{dialect}: {source}");
        }
        let class = receiver("[::C new] missing", dialect, &providers).expect(dialect);
        assert!(!class.provides_method());
        for source in [
            "oo::class create ::C {method ping {} {}}; ::C create ::obj; ::obj ping",
            "oo::class create ::C {method ping {} {}}; set handle [::C new]; $handle ping",
        ] {
            assert!(
                receiver(source, dialect, &[])
                    .expect(source)
                    .provides_method()
            );
        }
    }
}

#[test]
fn project_class_cards_preserve_caller_occupants_and_unknown_operand_barriers() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        let providers = vec![cards(
            "oo::class create ::C {method ping {} {}}; ::C create ::obj",
            dialect,
        )];
        for source in [
            "proc C {args} {}; [C new] ping",
            "proc C {args} {}; rename C {}; [C new] ping",
            "interp alias {} C {} list; [C new] ping",
            "unknown_effect; [C new] ping",
            "[C new] ping [unknown_operand]",
            "[C {*}{new}] ping",
            "[C new; C new] ping",
            "prefix[C new] ping",
            "proc obj {args} {}; obj ping",
            "proc obj {args} {}; rename obj {}; obj ping",
            "interp alias {} obj {} list; obj ping",
        ] {
            assert!(
                receiver(source, dialect, &providers).is_none(),
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn project_class_cards_keep_provider_tombstones_aliases_incarnations_and_conflicts() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        for library in [
            "oo::class create C {method ping {} {}}; rename C {}",
            "oo::class create C {method ping {} {}}; rename C Other",
            "oo::class create C {method ping {} {}}; unknown_effect",
            "oo::class create Other {method ping {} {}}; interp alias {} C {} Other",
            "oo::class create C {method ping {} {}}; C create obj; rename C {}; oo::class create C {}",
        ] {
            let providers = vec![cards(library, dialect)];
            assert!(
                receiver("[C new] ping", dialect, &providers)
                    .is_none_or(|class| !class.provides_method()),
                "{dialect}: {library}"
            );
            assert!(
                receiver("obj ping", dialect, &providers).is_none(),
                "{dialect}: {library}"
            );
        }
        let removed_instance = vec![cards(
            "oo::class create C {method ping {} {}}; C create obj; rename obj {}",
            dialect,
        )];
        assert!(receiver("obj ping", dialect, &removed_instance).is_none());
        assert!(
            receiver("[C new] ping", dialect, &removed_instance)
                .expect(dialect)
                .provides_method()
        );
        let providers = vec![
            cards("oo::class create C {method ping {} {}}", dialect),
            cards("oo::class create C {method pong {} {}}", dialect),
        ];
        assert!(receiver("[C new] ping", dialect, &providers).is_none());
        let providers = vec![cards(
            "oo::class create C {method ping {} {}}; rename C D",
            dialect,
        )];
        assert!(
            receiver("[D new] ping", dialect, &providers)
                .expect(dialect)
                .provides_method()
        );
    }
}

#[test]
fn project_class_cards_require_selected_constructor_shape_and_compatible_inputs() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        {
            let body = "self method new {} {}";
            let providers = vec![cards(
                &format!("oo::class create C {{{body}; method ping {{}} {{}}}}"),
                dialect,
            )];
            assert!(
                receiver("[C new] ping", dialect, &providers).is_none(),
                "{dialect}: {body}"
            );
        }
        let hidden = vec![cards(
            "oo::class create C {method ping {} {}}; oo::objdefine C unexport new",
            dialect,
        )];
        assert!(receiver("[C new] ping", dialect, &hidden).is_none());
        let providers = vec![cards("oo::class create C {method ping {} {}}", dialect)];
        assert!(receiver("[C missing] ping", dialect, &providers).is_none());
        assert!(receiver("[C create] ping", dialect, &providers).is_none());
        let other = if dialect == "tcl9.0" {
            "tcl8.6"
        } else {
            "tcl9.0"
        };
        assert!(receiver("[C new] ping", other, &providers).is_none());
    }
}

#[test]
fn project_constructor_body_coverage_retains_actual_explicit_source_attempt() {
    use tcl_binding::command_binding::OriginalSourceConstructorBodyDisposition as D;
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        let library_source = "oo::class create C {constructor {} { }; method ping {} {}}";
        let library = cards(library_source, dialect);
        let selected = receiver("[C new] ping", dialect, &[library]).expect(dialect);
        assert!(selected.provides_method(), "{dialect}");
        let attempt = selected.constructor_body_source_coverage().expect(dialect);
        assert_eq!(attempt.original_words().len(), 2);
        assert_eq!(
            tcl_syntax::word_rules::original_static_word_unicode_value(
                &attempt.original_words()[0]
            ),
            Some(b"C".to_vec()),
        );
        assert_eq!(
            tcl_syntax::word_rules::original_static_word_unicode_value(
                &attempt.original_words()[1]
            ),
            Some(b"new".to_vec()),
        );
        assert_eq!(attempt.original_words()[0].image().bytes(), b"[C new] ping");
        let coverage = attempt.body_coverage();
        assert_eq!(coverage.disposition(), D::CommandFreeRetainedBody);
        assert_eq!(coverage.original_members().len(), 2);
        assert_eq!(
            coverage
                .definition_body()
                .original_container()
                .image()
                .bytes(),
            library_source.as_bytes()
        );
        let body = coverage.constructor_body();
        assert_eq!(body.original_words().len(), 3);
        assert_eq!(
            body.original_container()
                .image()
                .bytes()
                .get(body.content_span().as_range()),
            Some(b" ".as_slice())
        );
        assert_eq!(
            coverage.declaring_input().has_logical_source_name_context(),
            dialect == "tcl"
        );
        assert_eq!(
            attempt.caller_input().has_logical_source_name_context(),
            dialect == "tcl"
        );

        let removed = receiver(
            "[C new] ping",
            dialect,
            &[cards(
                "oo::class create C {constructor {} {}; method ping {} {}}",
                dialect,
            )],
        )
        .expect(dialect);
        assert_eq!(
            removed
                .constructor_body_source_coverage()
                .expect(dialect)
                .body_coverage()
                .disposition(),
            D::ExplicitlyRemoved
        );
        // An actual move keeps the selected immutable factory; it does not
        // turn the empty-body removal report into a default-chain proof.
        let moved = receiver(
            "[D new] ping",
            dialect,
            &[cards(
                "oo::class create C {constructor {} { }; method ping {} {}}; rename C D",
                dialect,
            )],
        )
        .expect(dialect);
        assert_eq!(
            moved
                .constructor_body_source_coverage()
                .expect(dialect)
                .body_coverage()
                .disposition(),
            D::CommandFreeRetainedBody
        );
    }
}

#[test]
fn project_constructor_body_coverage_preserves_missing_mro_and_effect_barriers() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.6", "tcl9.0"] {
        for library_source in [
            // No constructor is not a demonstrated default body.
            "oo::class create C {method ping {} {}}",
            "oo::class create C {constructor {} {unknown_effect}; method ping {} {}}",
            "oo::class create C {constructor {} {set local 1}; method ping {} {}}",
            "oo::class create Base {constructor {} { }}; oo::class create C {superclass Base; method ping {} {}}",
            "oo::class create Base {}; oo::class create C {superclass Base; constructor {} { }; method ping {} {}}",
            "oo::class create C {constructor {} { }; method ping {} {}}; oo::define C constructor {} {unknown_effect}",
            "oo::class create C {constructor {} { }; method ping {} {}}; unknown_effect",
            "oo::class create C {constructor {} { }; method ping {} {}}; rename C {}; oo::class create C {method ping {} {}}",
        ] {
            let selected = receiver("[C new] ping", dialect, &[cards(library_source, dialect)]);
            assert!(
                selected
                    .as_ref()
                    .and_then(|selected| selected.constructor_body_source_coverage())
                    .is_none(),
                "{dialect}: {library_source}"
            );
        }
        let source = "oo::class create C {constructor {} { }; method ping {} {}}";
        let analysis = Analyser::new().analyse(source, dialect);
        let class =
            tcl_binding::registry_invocation::source_structure::source_class_declaration_at(
                source, &analysis, 0,
            )
            .expect(dialect);
        assert!(class.constructor_body_source_coverage(&analysis).is_some());
        let mut stale = analysis.clone();
        stale.resolved_input = Some(
            Analyser::new()
                .analyse(source, if dialect == "tcl" { "tcl9.0" } else { "tcl" })
                .resolved_input
                .unwrap(),
        );
        assert!(
            class.constructor_body_source_coverage(&stale).is_none(),
            "{dialect}"
        );
        let changed = Analyser::new().analyse(&source.replace("{ }", "{unknown_effect}"), dialect);
        assert!(
            class.constructor_body_source_coverage(&changed).is_none(),
            "{dialect}"
        );
    }
}

/// Salsa memoises these captures for every workspace file, so each must name
/// its declaring realm without keeping that file's whole binding state alive.
#[test]
fn project_source_captures_outlive_their_declaring_realm() {
    crate::install_surfaces();
    let source = "oo::class create C {method ping {} {}}; C create obj; proc p {a} {}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let realm = std::sync::Arc::downgrade(
        tcl_binding::command_binding::body_report::BodyReport::retained_command_realm_arc(
            &analysis,
        )
        .unwrap(),
    );
    let cards = OriginalProjectClassCards::capture(&analysis).unwrap();
    let roles = OriginalProjectProcedureRoles::capture(&analysis).unwrap();
    let headers = OriginalProjectFactoryHeaders::capture(&analysis).unwrap();
    drop(analysis);
    assert!(
        realm.upgrade().is_none(),
        "a capture kept its declaring realm"
    );
    assert!(headers.matches_declaring_owner());
    let call = "p 1";
    let caller = Analyser::new().analyse(call, "tcl8.6");
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        call,
        0,
        caller.body_lexer_config.unwrap(),
    )
    .pop()
    .unwrap();
    let roles = [roles];
    let arguments = original_project_procedure_arguments(call, &caller, &command, &roles);
    assert_eq!(
        arguments.unwrap().declaration().metadata().params[0].name,
        "a"
    );
    assert_eq!(
        cards
            .named_instance_display_reports()
            .into_iter()
            .map(|(name, class)| (name, class.qualified_name.clone()))
            .collect::<Vec<_>>(),
        [("::obj".to_owned(), "::C".to_owned())]
    );
}
