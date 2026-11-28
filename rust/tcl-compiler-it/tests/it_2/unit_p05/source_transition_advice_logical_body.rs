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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/logical_body.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::registry_invocation::source_structure::OriginalRegistrySource;
use tcl_compiler::registry_invocation::source_structure::source_registry_words;

fn analyse_source(source: &str) -> tcl_compiler::analyser::AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

fn words_at(
    source: &str,
    analysis: &tcl_compiler::analyser::AnalysisResult,
    fragment: &str,
) -> Option<tcl_compiler::registry_invocation::source_structure::OriginalRegistryWords> {
    let offset = source.find(fragment)?;
    let config = analysis.body_lexer_config?;
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(
        fragment,
        u32::try_from(offset).ok()?,
        config,
    )
    .remove(0);
    source_registry_words(source, analysis, &segment)
}

#[test]
fn logical_cursor_regions_keep_selected_same_frame_bodies_and_inert_data_distinct() {
    crate::install_surfaces();
    for source in [
        "proc p {} {while 1 {set nested 1; }}",
        "proc p {} {if 1 {set nested 1; }}",
        "apply {{} {while 1 {set nested 1; }}}",
        "apply {{} {if 1 {set nested 1; }}}",
    ] {
        let analysis = analyse_source(source);
        let image = tcl_lexer::SourceImage::document(source);
        let config = analysis.body_lexer_config.unwrap();
        let offset = u32::try_from(source.find("nested").unwrap()).unwrap();
        let frame = analysis
            .original_variable_frame_in_source(&image, config, offset)
            .expect(source);
        assert!(frame.source().text.try_text().unwrap().contains("nested"));
        let mut changed = config;
        changed.strict_quoting = !changed.strict_quoting;
        assert!(
            analysis
                .original_variable_frame_in_source(&image, changed, offset)
                .is_none()
        );
    }
    for source in [
        "proc p {} {set data {inert}}",
        "apply {{} {set data {inert}}}",
        "proc p {} {namespace eval N {set inert 1}}",
        "apply {{} {namespace eval N {set inert 1}}}",
        "proc p {} {apply {{required} {set inert 1}}}",
    ] {
        let analysis = analyse_source(source);
        let image = tcl_lexer::SourceImage::document(source);
        let offset = u32::try_from(source.find("inert").unwrap()).unwrap();
        assert!(
            analysis
                .original_variable_frame_in_source(
                    &image,
                    analysis.body_lexer_config.unwrap(),
                    offset
                )
                .is_none(),
            "{source}"
        );
    }
}

#[test]
fn logical_selected_frame_children_keep_root_current_and_unknown_source_owners_distinct() {
    crate::install_surfaces();
    for (source, fragment, expected_level) in [
        (
            "namespace eval N {proc outer {} {uplevel #0 {proc inner {} {set x INNER; puts $x}}}}\n",
            "proc inner {} {set x INNER; puts $x}",
            tcl_registry::FrameLevel::Absolute(0),
        ),
        (
            "namespace eval N {proc outer {} {uplevel 0 {proc inner {} {set x INNER; puts $x}}}}\n",
            "proc inner {} {set x INNER; puts $x}",
            tcl_registry::FrameLevel::Relative(0),
        ),
    ] {
        let analysis = analyse_source(source);
        let input = analysis.resolved_input.as_ref().unwrap();
        let words = words_at(source, &analysis, fragment).expect(fragment);
        let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
            panic!("selected original source frame body")
        };
        assert_eq!(advice.logical_source_input(), Some(input));
        let parent = advice.logical_source_body().unwrap();
        assert_eq!(
            parent
                .source_words()
                .with_source_schema(input.borrowed_context_registry(), |schema| {
                    schema.authored_logical_source_frame_argument_layout()
                }),
            Some(Some(
                tcl_registry::frame_effect::FrameArgumentResolution::Valid {
                    level_word_len: 1,
                    level: expected_level,
                }
            ))
        );
        assert_ne!(
            words.source_script_bodies(input.borrowed_context_registry()),
            [] as [tcl_compiler::registry_invocation::OriginalSourceScriptBody; 0]
        );
        assert!(words_at(source, &analysis, "puts $x").is_some());
        assert!(!words.operands_preserve_source_lookup());
        assert!(advice.original_head().native_input().is_none());
        assert!(words_at(&format!("{source} "), &analysis, fragment).is_none());
        let mut changed = analysis.clone();
        changed.body_lexer_config = Some(tcl_lexer::LexerConfig {
            strict_quoting: !input.lexer_config().strict_quoting,
            ..input.lexer_config()
        });
        assert!(words_at(source, &changed, fragment).is_none());
    }
}

#[test]
fn logical_sequential_selected_frame_bodies_keep_exact_source_owners() {
    crate::install_surfaces();
    let source = "set x ROOT\nnamespace eval N {proc p {} {set x LOCAL; uplevel #0 {puts $x}; uplevel 0 {puts $x}}}\n";
    let analysis = analyse_source(source);
    let input = analysis.resolved_input.as_ref().unwrap();
    for (fragment, level) in [
        ("uplevel #0 {puts $x}", b"#0".as_slice()),
        ("uplevel 0 {puts $x}", b"0".as_slice()),
    ] {
        let words = words_at(source, &analysis, fragment).unwrap();
        let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
            panic!("actual original selected-frame advice")
        };
        assert_eq!(advice.logical_source_input(), Some(input));
        assert!(advice.original_head().native_input().is_none());
        let offset = source.find(fragment).unwrap() + fragment.find("puts").unwrap();
        let tail = &source[offset..];
        let segment = tcl_source::segment::segment_commands_with_offset_and_config(
            &tail[..tail.find('}').unwrap()],
            u32::try_from(offset).unwrap(),
            input.lexer_config(),
        )
        .remove(0);
        let child = source_registry_words(source, &analysis, &segment).unwrap();
        let OriginalRegistrySource::SourceTransitions(child_advice) = child.source() else {
            panic!("actual original child advice")
        };
        let owner = child_advice.logical_source_body().unwrap();
        assert_eq!(
            owner.original_container().image().bytes(),
            source.as_bytes()
        );
        assert_eq!(
            owner.source_words().arguments()[0].literal_bytes(),
            Some(level)
        );
        assert!(words_at(&format!("{source} "), &analysis, fragment).is_none());
    }
}

#[test]
fn logical_selected_frame_mutations_still_withdraw_following_source_advice() {
    crate::install_surfaces();
    for body in [
        "uplevel #0 {rename ::uplevel {}}",
        "uplevel 0 {rename ::uplevel {}}",
        "uplevel #0 {unknown missing}",
        "uplevel $level {puts $x}",
        "uplevel 1 {puts $x}",
    ] {
        let source = format!(
            "namespace eval N {{proc p {{}} {{set x LOCAL; {body}; uplevel 0 {{puts $x}}}}}}\n"
        );
        let analysis = analyse_source(&source);
        assert!(
            words_at(&source, &analysis, "uplevel 0 {puts $x}").is_none(),
            "{body}"
        );
    }
}

#[test]
fn logical_empty_transition_recipe_keeps_residual_naming_writes_uncovered() {
    crate::install_surfaces();
    let source = "namespace eval N {proc p {} {unknown missing; uplevel #0 {puts $x}}}";
    let analysis = analyse_source(source);
    let input = analysis.resolved_input.as_ref().unwrap();
    let words = words_at(source, &analysis, "unknown missing").unwrap();
    assert_eq!(
        words.with_source_schema(input.borrowed_context_registry(), |schema| {
            assert_eq!(schema.state_transitions().facts(), []);
            schema.effects().accesses().iter().any(|access| {
                access.mode != tcl_registry::world_effect::EffectAccessMode::Read
                    && matches!(
                        access.domain,
                        tcl_registry::world_effect::WorldStateDomain::CommandBindings
                            | tcl_registry::world_effect::WorldStateDomain::NamespaceLookup
                    )
            })
        }),
        Some(true)
    );
    assert!(words_at(source, &analysis, "uplevel #0 {puts $x}").is_none());
}

#[test]
fn logical_deferred_source_lookup_keeps_scalar_effects_and_binding_barriers_separate() {
    crate::install_surfaces();
    for (source, fragment) in [
        (
            "set x ROOT\nnamespace eval N {proc p {} {set x LOCAL; uplevel #0 {puts $x}}}\n",
            "uplevel #0 {puts $x}",
        ),
        (
            "set x ROOT\nnamespace eval N {proc p {} {set x LOCAL; uplevel 0 {puts $x}}}\n",
            "uplevel 0 {puts $x}",
        ),
    ] {
        let analysis = analyse_source(source);
        let input = analysis.resolved_input.as_ref().unwrap();
        let words = words_at(source, &analysis, fragment).expect(fragment);
        let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
            panic!("original conditional Logical body owner")
        };
        assert_eq!(advice.logical_source_input(), Some(input));
        assert!(advice.original_head().native_input().is_none());
        assert!(advice.obligations().contains(
            &tcl_compiler::command_binding::SourceCommandTransitionObligation::DeferredLogicalBodyApplicability
        ));
        assert!(advice.logical_source_body().unwrap().matches_source(
            &tcl_lexer::SourceImage::document(source),
            input.lexer_config(),
        ));
        assert_eq!(
            words.with_source_schema(input.borrowed_context_registry(), |schema| schema
                .authored_logical_source_argument_roles()
                .1),
            Some(true)
        );
        assert_ne!(
            words.source_script_bodies(input.borrowed_context_registry()),
            [] as [tcl_compiler::registry_invocation::OriginalSourceScriptBody; 0]
        );
        assert!(!words.operands_preserve_source_lookup());
        assert!(words_at(&format!("{source} "), &analysis, fragment).is_none());
        let mut changed = analysis.clone();
        changed.body_lexer_config = Some(tcl_lexer::LexerConfig {
            strict_quoting: !input.lexer_config().strict_quoting,
            ..input.lexer_config()
        });
        assert!(words_at(source, &changed, fragment).is_none());
    }
    for source in [
        "namespace eval N {proc uplevel args {}; proc p {} {set x LOCAL; uplevel #0 {puts $x}}}",
        "namespace eval N {proc p {} {set x LOCAL; rename ::uplevel {}; uplevel #0 {puts $x}}}",
        "namespace eval N {proc p {} {set x LOCAL; unknown; uplevel #0 {puts $x}}}",
        "namespace eval N {proc p {} {set x LOCAL; unknown missing; uplevel #0 {puts $x}}}",
        "namespace eval N {proc p {} {set x LOCAL; command_without_catalogue; uplevel #0 {puts $x}}}",
    ] {
        let analysis = analyse_source(source);
        assert!(
            words_at(source, &analysis, "uplevel #0 {puts $x}").is_none(),
            "{source}"
        );
    }
}

#[test]
fn logical_deferred_source_body_retains_nested_schema_and_parent_geometry() {
    crate::install_surfaces();
    // naming.minifier.complete-logical-metadata
    // docs/design/analysis/name-resolution-proofs/minifier-complete-logical-metadata.md
    let source = "proc p {v} {foreach x $v {if {$x} {puts $x}}}\n";
    let analysis = analyse_source(source);
    let input = analysis.resolved_input.as_ref().unwrap();
    for (fragment, complete_roles) in [
        ("foreach x $v {if {$x} {puts $x}}", true),
        ("if {$x} {puts $x}", true),
        ("puts $x", false),
    ] {
        let words = words_at(source, &analysis, fragment).expect(fragment);
        let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
            panic!("missing genuine Logical deferred body owner");
        };
        assert_eq!(advice.logical_source_input(), Some(input));
        assert!(advice.original_head().native_input().is_none());
        assert!(advice.obligations().contains(
            &tcl_compiler::command_binding::SourceCommandTransitionObligation::DeferredLogicalBodyApplicability
        ));
        let body = advice.logical_source_body().unwrap();
        assert!(body.matches_source(
            &tcl_lexer::SourceImage::document(source),
            input.lexer_config()
        ));
        assert!(body.matches_context(&input.context_registry()));
        assert!(
            advice
                .original_words()
                .iter()
                .all(|word| word.span().start() >= body.content_span().start()
                    && word.span().end() <= body.content_span().end())
        );
        assert!(!words.operands_preserve_source_lookup());
        // The dynamic puts operand cannot select its Channel role.
        // Complete control-body roles remain independently required.
        assert_eq!(words.roles().is_some(), complete_roles, "{fragment}");
        assert_eq!(
            words.with_source_schema(&input.context_registry(), |schema| schema
                .authored_source_argument_roles()
                .1),
            Some(complete_roles)
        );
    }
}

#[test]
fn logical_deferred_source_body_keeps_mutations_and_cooked_geometry_separate() {
    crate::install_surfaces();
    // naming.minifier.complete-logical-metadata
    // docs/design/analysis/name-resolution-proofs/minifier-complete-logical-metadata.md
    let source = "proc p {} {proc puts {args} {}; puts inner}\nputs outer\n";
    let analysis = analyse_source(source);
    assert!(words_at(source, &analysis, "puts inner").is_none());
    assert!(words_at(source, &analysis, "puts outer").is_some());
    let cooked = r#"proc p {} "puts\u0020inner""#;
    let cooked_analysis = analyse_source(cooked);
    let parent = words_at(cooked, &cooked_analysis, cooked).unwrap();
    assert_eq!(
        parent.source_script_bodies(
            &cooked_analysis
                .resolved_input
                .as_ref()
                .unwrap()
                .context_registry()
        ),
        [] as [tcl_compiler::registry_invocation::OriginalSourceScriptBody; 0]
    );
    assert!(words_at(cooked, &cooked_analysis, r"puts\u0020inner").is_none());
    for source in [
        "proc puts {args} {}; proc p {} {puts inner}",
        "proc A::p {} {puts inner}",
    ] {
        let analysis = analyse_source(source);
        assert!(
            words_at(source, &analysis, "puts inner").is_none(),
            "{source}"
        );
    }
}
#[test]
fn logical_deferred_substitutions_keep_original_body_and_evaluation_order() {
    crate::install_surfaces();
    // naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    let source = "proc p {} {return [join [string index abc 99]]}\n";
    let analysis = analyse_source(source);
    let input = analysis.resolved_input.as_ref().unwrap();
    for fragment in ["join [string index abc 99]", "string index abc 99"] {
        let words = words_at(source, &analysis, fragment).expect(fragment);
        let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
            panic!("missing deferred original substitution body");
        };
        assert_eq!(advice.logical_source_input(), Some(input));
        assert!(advice.original_head().native_input().is_none());
        assert!(advice.obligations().contains(
            &tcl_compiler::command_binding::SourceCommandTransitionObligation::DeferredLogicalBodyApplicability
        ));
        let body = advice.logical_source_body().unwrap();
        assert!(body.matches_source(
            &tcl_lexer::SourceImage::document(source),
            input.lexer_config()
        ));
        assert_eq!(
            source.get(body.content_span().as_range()),
            Some("return [join [string index abc 99]]")
        );
        assert!(!words.operands_preserve_source_lookup());
    }
    let changed = "proc p {} {return [list [rename string {}] [string index abc 99]]}\n";
    let changed_analysis = analyse_source(changed);
    assert!(words_at(changed, &changed_analysis, "rename string {}").is_some());
    assert!(words_at(changed, &changed_analysis, "string index abc 99").is_none());
}

#[test]
fn logical_deferred_substitutions_withdraw_missing_and_changed_owners() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let source = "proc p {} {return [string index abc 99]}\n";
    let baseline = analyse_source(source);
    assert!(words_at(source, &baseline, "string index abc 99").is_some());
    assert!(words_at(&format!("{source} "), &baseline, "string index abc 99").is_none());
    let mut changed = baseline.clone();
    changed.body_lexer_config = Some(tcl_lexer::LexerConfig {
        strict_quoting: !baseline.body_lexer_config.unwrap().strict_quoting,
        ..baseline.body_lexer_config.unwrap()
    });
    assert!(words_at(source, &changed, "string index abc 99").is_none());
    let mut missing = baseline.clone();
    missing.resolved_input = None;
    assert!(words_at(source, &missing, "string index abc 99").is_none());
    let mut foreign = baseline;
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let commands = std::sync::Arc::new(tcl_registry::CommandRegistry::build_default());
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::context_for_profile(profile).with_command_store(commands),
    );
    foreign.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    ));
    assert!(words_at(source, &foreign, "string index abc 99").is_none());
}
#[test]
fn logical_unicode_body_children_keep_exact_original_source_geometry() {
    crate::install_surfaces();
    // naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    let source = "proc π {} {return [string index café 99]}\n";
    let baseline = analyse_source(source);
    let words = words_at(source, &baseline, "string index café 99").unwrap();
    let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
        panic!("missing genuine Unicode deferred body");
    };
    assert_eq!(
        advice.logical_source_input(),
        baseline.resolved_input.as_ref()
    );
    assert!(advice.original_head().native_input().is_none());
    assert_eq!(
        source.get(
            advice
                .logical_source_body()
                .unwrap()
                .content_span()
                .as_range()
        ),
        Some("return [string index café 99]")
    );
    let cooked = r#"proc p {} "puts\u0020café""#;
    let cooked_analysis = analyse_source(cooked);
    assert!(words_at(cooked, &cooked_analysis, r"puts\u0020café").is_none());
    let mut changed = baseline.clone();
    changed.body_lexer_config = Some(tcl_lexer::LexerConfig {
        strict_quoting: !baseline.body_lexer_config.unwrap().strict_quoting,
        ..baseline.body_lexer_config.unwrap()
    });
    assert!(words_at(source, &changed, "string index café 99").is_none());
    assert!(words_at(&format!("{source} "), &baseline, "string index café 99").is_none());
    let native = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    if let Some(words) = words_at(source, &native, "string index café 99")
        && let OriginalRegistrySource::SourceTransitions(advice) = words.source()
    {
        assert!(advice.logical_source_input().is_none());
        assert!(!advice.obligations().contains(
            &tcl_compiler::command_binding::SourceCommandTransitionObligation::DeferredLogicalBodyApplicability
        ));
    }
}

#[test]
fn logical_computed_heads_keep_children_and_refuse_parent_dispatch() {
    crate::install_surfaces();
    // naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    for source in ["[list puts] VALUE", "proc p {} {[list puts] VALUE}"] {
        let analysis = analyse_source(source);
        let child = words_at(source, &analysis, "list puts").unwrap();
        assert_eq!(child.command(), "list");
        let OriginalRegistrySource::SourceTransitions(advice) = child.source() else {
            panic!("missing original computed-head child point");
        };
        assert_eq!(
            advice.logical_source_input(),
            analysis.resolved_input.as_ref()
        );
        assert_eq!(
            advice.logical_source_body().is_some(),
            source.starts_with("proc")
        );
        assert!(words_at(source, &analysis, "[list puts] VALUE").is_none());
    }
    for source in [
        "[list puts] [rename string {}] [string index café 99]",
        "proc p {} {[list puts] [rename string {}] [string index café 99]}",
    ] {
        let analysis = analyse_source(source);
        assert!(words_at(source, &analysis, "rename string {}").is_some());
        assert!(words_at(source, &analysis, "string index café 99").is_none());
    }
    let source = "proc p {} {[list puts] VALUE}";
    let mut missing = analyse_source(source);
    missing.resolved_input = None;
    assert!(words_at(source, &missing, "list puts").is_none());
}

#[test]
fn logical_lambda_children_use_their_own_scope_and_keep_outer_unknown_effects() {
    crate::install_surfaces();
    for source in [
        "apply {{} {set local 1; puts $local}}",
        "namespace eval Caller {apply {{} {set local 1; puts $local}}}",
    ] {
        let analysis = analyse_source(source);
        let input = analysis.resolved_input.as_ref().unwrap();
        let words = words_at(source, &analysis, "set local 1")
            .expect("genuine explicit lambda child inventory");
        let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
            panic!("Logical source owner");
        };
        assert!(advice.original_head().native_input().is_none());
        let mut foreign_config = input.lexer_config();
        foreign_config.strict_quoting = !foreign_config.strict_quoting;
        let _foreign = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            input.context_registry(),
            foreign_config,
        );
        let image = tcl_lexer::SourceImage::document(source);
        let config = input.lexer_config();
        let write = u32::try_from(source.find("local 1").unwrap()).unwrap();
        let read = u32::try_from(source.find("$local").unwrap() + 1).unwrap();
        let write = analysis
            .original_variable_symbol_in_source(&image, config, write)
            .expect("source-only lambda local declaration");
        let read = analysis
            .original_variable_symbol_in_source(&image, config, read)
            .expect("source-only lambda local reference");
        assert_eq!(write.symbol(), read.symbol());
        assert!(matches!(
            read.symbol().slot(),
            tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableSlot::Local { .. }
        ));
        assert!(!analysis.original_variable_rename_is_complete(read.symbol()));
    }
    for (source, child, later) in [
        (
            "apply {{} {rename ::set {}}}; set after 1",
            "rename ::set {}",
            "set after 1",
        ),
        (
            "namespace eval N {apply {{} {namespace eval X {proc introduced {} {}}}}; set after 1}",
            "namespace eval X {proc introduced {} {}}",
            "set after 1",
        ),
    ] {
        let analysis = analyse_source(source);
        assert!(words_at(source, &analysis, child).is_some(), "{source}");
        if let Some(later) = words_at(source, &analysis, later) {
            let OriginalRegistrySource::SourceTransitions(_advice) = later.source() else {
                panic!("original Logical later call");
            };
        }
    }
    for source in [
        "apply {{argument} {set local 1}}",
        r"apply {{{argument D\u0045FAULT}} {set local 1}}",
        "proc apply args {}; apply {{} {set local 1}}",
    ] {
        let analysis = analyse_source(source);
        assert!(
            words_at(source, &analysis, "set local 1").is_none(),
            "{source}"
        );
    }
}
#[test]
fn uncertain_logical_parent_keeps_possible_body_syntax_without_caller_or_handler_closure() {
    crate::install_surfaces();
    let source =
        "namespace eval N {proc p {} {uplevel 1 {puts $relative}; uplevel 1 {puts $::Target::x}}}";
    let analysis = analyse_source(source);
    let words = words_at(source, &analysis, "uplevel 1 {puts $::Target::x}").unwrap();
    let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
        panic!("original conditional source advice")
    };
    assert_ne!(advice.uncertain_operations(), []);
    assert_eq!(
        advice.logical_source_input(),
        analysis.resolved_input.as_ref()
    );
    assert_eq!(
        words.roles(),
        Some([(1, tcl_registry::ArgRole::Body)].as_slice())
    );
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    let bodies = words.source_script_bodies(&context);
    assert_eq!(bodies.len(), 1);
    assert_eq!(
        &source[bodies[0].content_span().as_range()],
        "puts $::Target::x"
    );
    assert!(
        words_at(source, &analysis, "puts $::Target::x").is_none(),
        "unknown caller never obtains a child lookup namespace"
    );
    let altered = format!("{source} ");
    assert!(words_at(&altered, &analysis, "uplevel 1 {puts $::Target::x}").is_none());
    for source in [
        "namespace eval N {}; rename ::if ::N::routed; namespace eval N {proc p {} {routed 1 {puts $::Target::x}}}",
        "namespace eval N {}; rename ::if ::N::routed; namespace eval N {namespace export routed}; namespace eval Use {namespace import ::N::routed; proc p {} {routed 1 {puts $::Target::x}}}",
    ] {
        let analysis = analyse_source(source);
        let selected = words_at(source, &analysis, "routed 1 {puts $::Target::x}").unwrap();
        assert_eq!(selected.command(), "if");
        let OriginalRegistrySource::SourceTransitions(advice) = selected.source() else {
            panic!("authentic selected moved/imported descriptor")
        };
        assert_ne!(advice.lineage(), []);
    }
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "N::uplevel",
        arity: tcl_registry::Arity::exact(2),
        arg_roles: &[(0, tcl_registry::ArgRole::Body)],
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::context_for_profile(profile)
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let source = "namespace eval N {proc p {} {unknown; uplevel 1 {puts $::Target::x}}}";
    let analysis = tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, "presentation");
    let words = words_at(source, &analysis, "uplevel 1 {puts $::Target::x}").unwrap();
    assert_eq!(words.command(), "N::uplevel");
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    assert_eq!(
        words.roles(),
        Some([(0, tcl_registry::ArgRole::Body)].as_slice())
    );
    let root_body = words.operands()[1].as_ref().unwrap().word().unwrap();
    assert!(
        words
            .source_script_bodies(&context)
            .iter()
            .all(|body| body.original_container() != root_body),
        "local descriptor never borrows the root uplevel Body operand"
    );
    for source in [
        "namespace eval N {proc p {} {uplevel 1 {}; proc uplevel args {}; uplevel 1 {puts $::Target::x}}}",
        "namespace eval N {proc p {} {uplevel 1 {}; unregistered 1 {puts $::Target::x}}}",
        "namespace eval N {proc p {} {uplevel 1 {}; $head 1 {puts $::Target::x}}}",
    ] {
        let analysis = analyse_source(source);
        let fragment = if source.contains("unregistered 1") {
            "unregistered 1 {puts $::Target::x}"
        } else if source.contains("$head 1") {
            "$head 1 {puts $::Target::x}"
        } else {
            "uplevel 1 {puts $::Target::x}"
        };
        assert!(words_at(source, &analysis, fragment).is_none(), "{source}");
    }
}
