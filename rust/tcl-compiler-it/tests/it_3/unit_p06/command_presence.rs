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

//! Moved from `tcl-compiler/src/command_binding/command_presence.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;
//
//
//
//

#[test]
fn fixed_function_advice_requires_the_original_closed_native_table() {
    crate::install_surfaces();
    let owner = tcl_registry::model::ingress::static_context_for("tcl8.4");
    let registry = owner.commands();
    let profile = registry.profile().expect("actual Tcl 8.4 fixture");
    for (function, expected) in [
        ("sin", SourceCommandSlotPresence::present()),
        ("min", SourceCommandSlotPresence::absent()),
        ("custom", SourceCommandSlotPresence::absent()),
    ] {
        let source = format!("expr {{{function}(1)}}");
        let site = u32::try_from(source.find(function).unwrap()).unwrap();
        for unknown_entry in [false, true] {
            let bindings = SourceCommandBindings::analyse_with_options(
                &source,
                tcl_lexer::LexerConfig::from_grammar(profile.grammar),
                owner.commands().facts(),
                tcl_compiler::command_binding::SourceAnalysisOptions {
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        profile,
                    )),
                    native_compilation:
                        tcl_compiler::environment_ingress::authoring_native_compilation(),
                    unknown_entry,
                    ..Default::default()
                },
            );
            assert_eq!(
                bindings.diagnostic_math_function_presence_at(registry.facts(), function, site),
                if unknown_entry {
                    SourceCommandSlotPresence::unavailable()
                } else {
                    expected.clone()
                }
            );
            let script = tcl_names::origin::ExecutedScriptSource::contiguous(
                std::sync::Arc::clone(bindings.source_origin().unwrap()),
                &source,
                0,
            )
            .unwrap();
            assert!(
                bindings
                    .implicit_math_invocations_for_script(&script)
                    .iter()
                    .all(|call| call.fixed_prerequisite().is_none())
            );
        }
    }
}

fn logical_source_input() -> tcl_compiler::analyser::ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::projected_from_point(
        "logical-slot-source-advice",
        &[],
        "Explicit Logical source advice",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    )
    .intern();
    tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    )
}

#[test]
fn logical_source_slot_advice_requires_authentic_complete_ingress() {
    crate::install_surfaces();
    // naming.consumer.original-workspace-diagnostic-refinement
    // docs/design/analysis/name-resolution-proofs/original-workspace-diagnostic-refinement.md
    let input = logical_source_input();
    let context = input.context_registry();
    let dialect = tcl_native_model::InvocationDialect::of_profile(input.unit_profile());
    let options = tcl_compiler::command_binding::SourceAnalysisOptions {
        logical_source_input: Some(&input),
        invocation_dialect: Some(dialect),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let source = "missing";
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        input.lexer_config(),
        context.commands().facts(),
        options,
    );
    let genuine = bindings.invocation_at_source("", 0);
    assert_eq!(genuine.logical_source_name_advice_input(), Some(&input));
    assert_eq!(
        genuine.selected_slot_diagnostic_presence(),
        SourceCommandSlotPresence::absent()
    );
    for options in [
        tcl_compiler::command_binding::SourceAnalysisOptions {
            logical_source_input: None,
            ..options
        },
        tcl_compiler::command_binding::SourceAnalysisOptions {
            execution_name_policy: Some(tcl_syntax::naming::ExecutionNamePolicy::NativeRecipe(
                tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_6),
            )),
            ..options
        },
    ] {
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            input.lexer_config(),
            context.commands().facts(),
            options,
        );
        assert!(
            bindings
                .invocation_at_source("", 0)
                .logical_source_name_advice_input()
                .is_none()
        );
    }
    let mut foreign = input.lexer_config();
    foreign.strict_quoting = !foreign.strict_quoting;
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        foreign,
        context.commands().facts(),
        options,
    );
    assert!(
        bindings
            .invocation_at_source("", 0)
            .logical_source_name_advice_input()
            .is_none()
    );
}

#[test]
fn logical_source_slot_advice_keeps_unknown_and_hosted_contexts_outside_absence() {
    crate::install_surfaces();
    // naming.consumer.original-workspace-diagnostic-refinement
    // docs/design/analysis/name-resolution-proofs/original-workspace-diagnostic-refinement.md
    let input = logical_source_input();
    let context = input.context_registry();
    let options = tcl_compiler::command_binding::SourceAnalysisOptions {
        logical_source_input: Some(&input),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
            input.unit_profile(),
        )),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let source = "missing";
    let unknown = SourceCommandBindings::analyse_with_options(
        source,
        input.lexer_config(),
        context.commands().facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            unknown_entry: true,
            ..options
        },
    );
    assert_eq!(
        unknown
            .invocation_at_source("", 0)
            .selected_slot_diagnostic_presence(),
        SourceCommandSlotPresence::unavailable()
    );
    let hosted = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::ingress::resolve_environment("f5-irules").default_context_registry(),
        input.lexer_config(),
    );
    let hosted_context = hosted.context_registry();
    let hosted_options = tcl_compiler::command_binding::SourceAnalysisOptions {
        logical_source_input: Some(&hosted),
        ..options
    };
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        hosted.lexer_config(),
        hosted_context.commands().facts(),
        hosted_options,
    );
    let binding = bindings.invocation_at_source("", 0);
    assert!(binding.logical_source_name_advice_input().is_none());
    assert_eq!(
        binding.selected_slot_diagnostic_presence(),
        SourceCommandSlotPresence::unavailable()
    );
}

#[test]
fn math_slot_advice_uses_the_reached_post_operand_world() {
    crate::install_surfaces();
    let owner = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = owner.commands();
    let profile = registry.profile().unwrap();
    for (source, function, expected) in [
        (
            "expr {missing()}",
            "missing",
            SourceCommandSlotPresence::absent(),
        ),
        (
            "proc ::tcl::mathfunc::f {} {return 1}; expr {f()}",
            "f",
            SourceCommandSlotPresence::present(),
        ),
        (
            "rename ::tcl::mathfunc::sin {}; expr {sin(1)}",
            "sin",
            SourceCommandSlotPresence::absent(),
        ),
        (
            "proc unknown args {return HANDLED}; expr {missing()}",
            "missing",
            SourceCommandSlotPresence::unavailable(),
        ),
    ] {
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(
                ),
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.rfind(&format!("{function}(")).unwrap()).unwrap();
        assert_eq!(
            bindings.diagnostic_math_function_presence_at(registry.facts(), function, offset),
            expected,
            "{source}",
        );
    }
}

#[test]
fn logical_source_slot_advice_uses_the_retained_input_instead_of_site_kind() {
    crate::install_surfaces();
    // naming.consumer.original-workspace-diagnostic-refinement
    // docs/design/analysis/name-resolution-proofs/original-workspace-diagnostic-refinement.md
    let input = logical_source_input();
    for (source, expected) in [
        ("missing 1 2", SourceCommandSlotPresence::absent()),
        (
            "proc defined {} {}; defined",
            SourceCommandSlotPresence::present(),
        ),
        (
            "proc unknown args {return restored}; missing",
            SourceCommandSlotPresence::unavailable(),
        ),
    ] {
        let analysis = tcl_compiler::analyser::Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, input.analyser_profile().name);
        let offset = tcl_source::segment::segment_commands_with_offset_and_config(
            source,
            0,
            input.lexer_config(),
        )
        .last()
        .unwrap()
        .span
        .start();
        let binding = analysis
            .retained_command_realm()
            .unwrap()
            .invocation_at_source("", offset);
        assert!(binding.invocation_site().is_some(), "{source}");
        assert!(
            binding.original_recorded_head_name_input().is_none(),
            "{source}"
        );
        assert_eq!(
            binding.logical_source_name_advice_input(),
            Some(&input),
            "{source}"
        );
        assert_eq!(
            binding.selected_slot_diagnostic_presence(),
            expected,
            "{source}"
        );
        if expected.knowledge == tcl_core_types::Knowledge::Absent {
            assert_eq!(analysis.unresolved_command_sites.len(), 1);
            assert!(
                analysis
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W123)
            );
        }
    }
}

#[test]
fn logical_source_slot_advice_uses_the_interpreted_head_not_query_labels() {
    crate::install_surfaces();
    // naming.consumer.original-workspace-diagnostic-refinement
    // docs/design/analysis/name-resolution-proofs/original-workspace-diagnostic-refinement.md
    let input = logical_source_input();
    let source = "missing 1 2";
    let analysis = tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, input.analyser_profile().name);
    let realm = analysis.retained_command_realm().unwrap();
    let first = realm.invocation_at_source("set", 0);
    let second = realm.invocation_at_source("unrelated", 0);
    assert_eq!(first.logical_source_name_advice_input(), Some(&input));
    assert!(first.original_recorded_head_name_input().is_none());
    assert_eq!(
        first.selected_slot_presence(),
        SourceCommandSlotPresence::absent()
    );
    assert_eq!(
        second.selected_slot_diagnostic_presence(),
        SourceCommandSlotPresence::absent()
    );
    assert_eq!(analysis.unresolved_command_sites.len(), 1);
    assert_eq!(analysis.unresolved_command_sites[0].1, "missing");
}

/// Whether the analyser reports W123 (unresolved command) on the command
/// head written as `head` in `source` under `profile`.
fn w123_at(source: &str, profile: &str, head: &str) -> bool {
    tcl_compiler::analyser::Analyser::new()
        .analyse(source, profile)
        .diagnostics
        .iter()
        .any(|diagnostic| {
            diagnostic.code.to_string() == "W123"
                && source.get(diagnostic.span.start() as usize..diagnostic.span.end() as usize)
                    == Some(head)
        })
}

#[test]
fn original_slot_diagnostics_keep_opaque_heads_and_refuse_missing_producers() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let head = r"missing\uD800";
        assert!(
            w123_at(r"missing\uD800 argument", profile, head),
            "{profile}: an opaque missing head is still reported"
        );
        assert!(
            !w123_at(
                r"proc unknown args {return handled}; missing\uD800",
                profile,
                head
            ),
            "{profile}: a custom unknown handler withholds the report"
        );
        assert!(
            !w123_at(
                r"external::missing\uD800",
                profile,
                r"external::missing\uD800"
            ),
            "{profile}: an unknown namespace withholds the report"
        );
    }
}

#[test]
fn known_namespace_missing_head_has_closed_slot_advice() {
    crate::install_surfaces();
    for source in [
        "namespace eval ns {}; ns::missing hello",
        "namespace eval ns {proc cmd {arg} {puts $arg}}; ns::missing hello",
    ] {
        assert!(w123_at(source, "tcl8.6", "ns::missing"), "{source}");
    }
}

#[test]
fn qualified_absence_advice_requires_a_retained_namespace() {
    crate::install_surfaces();
    for (source, head, reported) in [
        ("external::operation", "external::operation", false),
        ("::external::operation", "::external::operation", false),
        (
            "namespace eval external {}; external::operation",
            "external::operation",
            true,
        ),
        (
            "namespace eval external {}; ::external::operation",
            "::external::operation",
            true,
        ),
        (
            "namespace eval external {}; external::::operation",
            "external::::operation",
            true,
        ),
        (
            "namespace eval external {}; external::child::operation",
            "external::child::operation",
            false,
        ),
        ("namespace eval external {}; external::", "external::", true),
        ("::operation", "::operation", true),
        (
            "namespace eval external {}; namespace delete external; external::operation",
            "external::operation",
            false,
        ),
        (
            "namespace eval external {}; namespace delete external; namespace eval external {}; external::operation",
            "external::operation",
            true,
        ),
    ] {
        assert_eq!(w123_at(source, "tcl8.6", head), reported, "{source}");
    }
}

#[test]
fn slot_presence_does_not_follow_missing_alias_targets() {
    crate::install_surfaces();
    assert!(!w123_at(
        "interp alias {} short {} missing; short",
        "tcl8.6",
        "short"
    ));
}

#[test]
fn absence_does_not_claim_custom_unknown_failure() {
    crate::install_surfaces();
    assert!(!w123_at(
        "proc unknown args {return handled}; missing",
        "tcl8.6",
        "missing"
    ));
}

#[test]
fn unclosed_normal_return_cannot_reuse_a_closed_slot_absence() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "jim"] {
        assert!(w123_at("missing", profile, "missing"), "{profile}");
    }
}

#[test]
fn import_wrapper_and_closed_default_fallback_are_separate() {
    crate::install_surfaces();
    assert!(!w123_at(
        "namespace eval n {proc helper {} {}; namespace export helper}; namespace import ::n::*; helper",
        "tcl8.6",
        "helper"
    ));
    assert!(w123_at("missing", "tcl8.6", "missing"));
}

#[test]
fn native_empty_and_trailing_tail_slots_use_the_common_lookup_owner() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        for (source, _head) in [
            ("proc {} {} {return yes}; {}", "{}"),
            (
                "namespace eval n {}; proc ::n:: {} {return yes}; ::n::",
                "::n::",
            ),
            ("proc tail: {} {return yes}; tail:", "tail:"),
        ] {
            let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, profile);
            assert!(
                analysis
                    .diagnostics
                    .iter()
                    .all(|diagnostic| diagnostic.code.to_string() != "W123"),
                "{profile}: {source}"
            );
        }
    }
}

#[test]
fn selected_native_fallback_head_retains_its_lookup_namespace() {
    crate::install_surfaces();
    let source = "namespace eval n {proc unknown args {return handled}; missing}";
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        // A namespace-local `unknown` is not the global fallback in Tcl, so the
        // head is still reported there; Jim withholds it.
        assert_eq!(
            w123_at(source, profile, "missing"),
            profile != "jim",
            "{profile}"
        );
    }
}
