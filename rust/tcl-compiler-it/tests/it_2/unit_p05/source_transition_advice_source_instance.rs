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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/source_instance.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::analyser::types::AnalysisResult;
use tcl_compiler::command_binding::SourceCommandTransitionObligation;
use tcl_compiler::registry_invocation::source_structure::source_class_instance_words_at;

fn receiver(
    source: &str,
    analysis: &AnalysisResult,
    marker: &str,
) -> Option<tcl_compiler::command_binding::OriginalSourceClassInstanceWords> {
    let offset = u32::try_from(source.find(marker).unwrap()).unwrap();
    source_class_instance_words_at(source, analysis, offset)
}

#[test]
fn original_class_instance_receiver_keeps_named_moves_alias_prefix_and_whole_vector() {
    crate::install_surfaces();
    // naming.source.original-class-instance-receiver
    // docs/design/analysis/name-resolution-proofs/source-original-class-instance-receiver.md
    let source = "oo::class create C {method ping {x} {}}; C create obj; rename obj moved; interp alias {} call {} moved ping; call value";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let words = receiver(source, &analysis, "call value").expect("original named receiver");
    assert_eq!(words.original_words().len(), 2);
    assert_eq!(
        words.arguments()[0].literal_bytes(),
        Some(b"ping".as_slice())
    );
    assert_eq!(
        words.arguments()[1].literal_bytes(),
        Some(b"value".as_slice())
    );
    assert_eq!(
        words.argument_input(0).unwrap().original_word(),
        words.argument_word(0)
    );
    assert!(words.argument_word(0).unwrap().span().start() < words.site().offset);
    assert_eq!(words.instance().name_input().unwrap().bytes(), b"obj");
    assert_eq!(
        words.instance().source_slot().unwrap().simple.as_bytes(),
        b"moved"
    );
    assert_eq!(words.instance().lineage().len(), 2);
    assert!(words.handle_binding().is_none());
    assert!(
        words
            .obligations()
            .contains(&SourceCommandTransitionObligation::UnknownEarlierMutation)
    );
    assert!(receiver(&source.replace("value", "other"), &analysis, "call other").is_none());
    assert_eq!(
        words
            .instance()
            .class_declaration()
            .source_class(&analysis)
            .unwrap()
            .name_input()
            .bytes(),
        b"C"
    );
}

#[test]
fn original_class_instance_receiver_named_handle_refuses_known_slot_moves_and_terminal_mutations() {
    crate::install_surfaces();
    // naming.source.original-class-instance-receiver
    // docs/design/analysis/name-resolution-proofs/source-original-class-instance-receiver.md
    let source = "oo::class create C {}; set o [C create obj]; $o ping";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let words = receiver(source, &analysis, "$o ping")
        .expect("same constructor source at original named slot");
    assert_eq!(
        words.instance().source_slot().unwrap().simple.as_bytes(),
        b"obj"
    );
    for source in [
        "oo::class create C {}; set o [C create obj]; rename obj moved; $o ping",
        "oo::class create C {}; C create obj; rename obj {}; obj ping",
        "oo::class create C {}; C create obj; proc obj args {}; obj ping",
        "oo::class create C {}; C create obj; rename C {}; obj ping",
        "oo::class create C {}; set o [C create obj]; rename obj {}; $o ping",
        "oo::class create C {}; set o [C new]; set o replacement; $o ping",
        "oo::class create C {}; set o [C new]; rename C {}; $o ping",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let marker = if source.contains("$o ping") {
            "$o ping"
        } else {
            "obj ping"
        };
        assert!(receiver(source, &analysis, marker).is_none(), "{source}");
    }
}

#[test]
fn original_class_instance_receiver_refuses_nonwhole_unknown_or_overridden_construction() {
    crate::install_surfaces();
    // naming.source.original-class-instance-receiver
    // docs/design/analysis/name-resolution-proofs/source-original-class-instance-receiver.md
    for source in [
        "oo::class create C {}; set o prefix[C new]; $o ping",
        "oo::class create C {}; set o [C new; puts other]; $o ping",
        "oo::class create C {}; set o [C {*}$args]; $o ping",
        "oo::class create C {self method new args {}}; set o [C new]; $o ping",
        "oo::class create C {self unexport new}; set o [C new]; $o ping",
        "oo::class create C {}; proc set args {}; set o [C new]; $o ping",
        "oo::class create C {}; set o [C new]; prefix$o ping",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let marker = if source.contains("prefix$o") {
            "prefix$o ping"
        } else {
            "$o ping"
        };
        assert!(receiver(source, &analysis, marker).is_none(), "{source}");
    }
}

#[test]
fn original_class_instance_receiver_keeps_future_body_without_borrowing_parent_handles() {
    crate::install_surfaces();
    // naming.source.original-class-instance-receiver
    // docs/design/analysis/name-resolution-proofs/source-original-class-instance-receiver.md
    let source = "proc p {} {set o [C new]; $o ping}; oo::class create C {}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let words = receiver(source, &analysis, "$o ping").expect("genuine future source body");
    assert!(words.source_body().is_some());
    assert!(
        words
            .obligations()
            .contains(&SourceCommandTransitionObligation::OriginalProcedureBodyApplicability)
    );
    assert!(
        words.obligations().contains(
            &SourceCommandTransitionObligation::FutureOriginalProcedureSourceApplicability
        )
    );
    for source in [
        "oo::class create C {}; set o [C new]; proc p {} {$o ping}; p",
        "oo::class create C {}; proc p {} {set o [C new]}; p; $o ping",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        assert!(receiver(source, &analysis, "$o ping").is_none(), "{source}");
    }
}

#[test]
fn original_class_instance_receiver_provider_layout_preserves_type_method_refusals() {
    crate::install_surfaces();
    // naming.source.original-class-instance-receiver
    // docs/design/analysis/name-resolution-proofs/source-original-class-instance-receiver.md
    for source in [
        "snit::type Type {method ping {} {}}; Type obj; obj ping",
        "snit::type Type {method ping {} {}}; Type create obj; obj ping",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let words = receiver(source, &analysis, "obj ping").expect(source);
        assert_eq!(words.instance().name_input().unwrap().bytes(), b"obj");
        assert_eq!(
            words
                .instance()
                .class_declaration()
                .source_class(&analysis)
                .unwrap()
                .name_input()
                .bytes(),
            b"Type"
        );
    }
    let source = "snit::type Type {typemethod obj {} {}}; Type obj; obj ping";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(receiver(source, &analysis, "obj ping").is_none());
}
#[test]
fn original_native_instance_and_handle_names_delegate_purpose_name_units() {
    crate::install_surfaces();
    // naming.source.original-class-instance-receiver
    // docs/design/analysis/name-resolution-proofs/source-original-class-instance-receiver.md
    // Source receipt coverage; no Unicode object creation or stored-value observation.
    let source =
        "oo::class create é {}; é create {obj α}; {obj α} ping; set hβ [é new]; ${hβ} ping";
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let analysis = Analyser::new().analyse(source, dialect);
        let named = receiver(source, &analysis, "{obj α} ping").unwrap();
        assert_eq!(
            named.instance().name_input().unwrap().bytes(),
            "obj α".as_bytes()
        );
        assert_eq!(
            named.instance().source_slot().unwrap().simple.as_bytes(),
            "obj α".as_bytes()
        );
        let held = receiver(source, &analysis, "${hβ} ping").unwrap();
        assert_eq!(
            held.handle_binding().unwrap().variable_input().bytes(),
            "hβ".as_bytes()
        );
        assert!(held.instance().name_input().is_none());
        assert!(held.instance().source_slot().is_none());
    }
}

#[test]
fn original_class_instance_receiver_keeps_anonymous_exact_setter_without_slot_or_cell() {
    crate::install_surfaces();
    // naming.source.original-class-instance-receiver
    // docs/design/analysis/name-resolution-proofs/source-original-class-instance-receiver.md
    for source in [
        "oo::class create C {}; set o [C new]; $o ping value",
        "oo::class create C {}; interp alias {} make {} C new; set o [make]; $o ping value",
        "oo::class create C {}; rename set store; store o [C new]; $o ping value",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let words = receiver(source, &analysis, "$o ping value").expect(source);
        assert!(words.instance().name_input().is_none());
        assert!(words.instance().source_slot().is_none());
        let setter = words.handle_binding().expect("genuine source setter");
        assert_eq!(setter.variable_input().bytes(), b"o");
        assert_eq!(setter.setter().original_words().len(), 3);
        assert_eq!(
            words.arguments()[0].literal_bytes(),
            Some(b"ping".as_slice())
        );
        assert!(
            words
                .obligations()
                .contains(&SourceCommandTransitionObligation::RegisteredHandleBindingApplicability)
        );
    }
}
#[test]
fn original_logical_class_instance_body_retains_source_axis_without_native_manufacturer_grant() {
    crate::install_surfaces();
    // naming.source.original-class-instance-receiver
    // docs/design/analysis/name-resolution-proofs/source-original-class-instance-receiver.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    for (source, _obligation) in [
        (
            "oo::class create C {}; proc p {} {set o [C new]; $o ping}",
            SourceCommandTransitionObligation::DeferredLogicalBodyApplicability,
        ),
        (
            "oo::class create C {}; if {1} {set o [C new]; $o ping}",
            SourceCommandTransitionObligation::ConditionalLogicalBodyApplicability,
        ),
    ] {
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::context_for_profile(profile),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        let analysis = Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name);
        let input = analysis.resolved_input.as_ref().unwrap();
        let ctor_at = u32::try_from(source.find("[C new").unwrap() + 1).unwrap();
        let constructor =
            tcl_compiler::registry_invocation::source_structure::source_constructor_call_at(
                source, &analysis, ctor_at,
            )
            .unwrap();
        let body = constructor.original_source_body().unwrap();
        let offset = u32::try_from(source.find("$o ping").unwrap()).unwrap();
        let plan = tcl_lexer::native_script_words_in(
            tcl_lexer::SourceImage::document(source),
            body.content_span(),
            input.lexer_config(),
        )
        .unwrap();
        let _words = plan
            .commands
            .iter()
            .find(|command| command.words[0].span().start() == offset)
            .unwrap();
        assert!(source_class_instance_words_at(source, &analysis, offset).is_none());
    }
}
