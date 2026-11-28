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

use crate::registry_invocation::source_structure::OriginalRegistrySource;

#[test]
fn logical_original_advice_words_keep_lossless_values_and_native_units_independent() {
    // naming.source.authored-command-transition-advice
    // docs/design/analysis/name-resolution-proofs/authored-command-transition-advice.md
    use super::{AdviceNamingPolicy, original_words};
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = crate::analyser::ResolvedAnalysisInput::new(profile, profile, context, config);
    assert!(input.has_logical_source_name_context());
    let source = r"rename café\uFFFD café\uD800";
    let plan = tcl_lexer::native_script_words_in(
        tcl_lexer::SourceImage::document(source),
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        config,
    )
    .unwrap();
    let originals = &plan.commands[0].words;
    let words = original_words(originals, &AdviceNamingPolicy::Logical(input)).unwrap();
    assert_eq!(words[1].value.as_deref(), Some("café�".as_bytes()));
    assert!(words[1].input.as_ref().unwrap().logical_input().is_some());
    assert!(words[1].input.as_ref().unwrap().native_input().is_none());
    assert_eq!(words[1].original, originals[1]);
    assert!(words[2].value.is_none());
    assert!(words[2].input.is_none());
    assert_eq!(words[2].original, originals[2]);
    assert_eq!(
        tcl_syntax::word_rules::original_static_word_source_bytes(&originals[2]).as_deref(),
        Some("café�".as_bytes())
    );

    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let native_plan = tcl_lexer::native_script_words_in(
        tcl_lexer::SourceImage::document(source),
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
    )
    .unwrap();
    let native = original_words(
        &native_plan.commands[0].words,
        &AdviceNamingPolicy::Native(dialect.authored_name_policy().unwrap()),
    )
    .unwrap();
    assert!(native[2].value.is_some());
    assert!(native[2].input.as_ref().unwrap().native_input().is_some());
    assert!(native[2].input.as_ref().unwrap().logical_input().is_none());
}

#[test]
fn original_move_qualifier_retains_the_complete_operand_and_rejects_other_projections() {
    // naming.interpreter.original-created-handle-source-body
    // docs/design/analysis/name-resolution-proofs/interpreter-original-created-handle-source-body.md
    // This is a source-projection guard, not a successful runtime rename.
    use super::{AdviceNamingPolicy, original_transition_subject_matches, original_words};
    use tcl_registry::{
        CommandBindingTransition, NamespaceTransition, NamespaceTransitionTarget, StateTransition,
        StateTransitions, TransitionSubject,
    };
    let source = "rename s ::N::held";
    for version in tcl_dialect::TclVersion::ALL {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let policy = dialect.authored_name_policy().unwrap();
        let plan = tcl_lexer::native_script_words_in(
            tcl_lexer::SourceImage::document(source),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        )
        .unwrap();
        let words =
            original_words(&plan.commands[0].words, &AdviceNamingPolicy::Native(policy)).unwrap();
        let input = words[2].input.as_ref().unwrap();
        let from = TransitionSubject::LocatedNativeBytes {
            value: b"s".to_vec(),
            argument_index: 0,
        };
        let to = TransitionSubject::LocatedNativeBytes {
            value: b"::N::held".to_vec(),
            argument_index: 1,
        };
        let qualifier = TransitionSubject::LocatedNativeBytes {
            value: b"::N".to_vec(),
            argument_index: 1,
        };
        let mut transitions = StateTransitions::default();
        transitions.push(StateTransition::Namespace(NamespaceTransition::Ensure {
            namespace: NamespaceTransitionTarget::Named(qualifier.clone()),
        }));
        transitions.push(StateTransition::CommandBinding(
            CommandBindingTransition::Move { from, to },
        ));
        assert!(original_transition_subject_matches(
            &qualifier,
            input,
            &transitions
        ));
        assert_eq!(input.bytes(), b"::N::held");
        let mut unrelated = StateTransitions::default();
        unrelated.push(StateTransition::Namespace(NamespaceTransition::Ensure {
            namespace: NamespaceTransitionTarget::Named(qualifier.clone()),
        }));
        assert!(!original_transition_subject_matches(
            &qualifier, input, &unrelated
        ));
        let foreign = TransitionSubject::LocatedNativeBytes {
            value: b"::Other".to_vec(),
            argument_index: 1,
        };
        assert!(!original_transition_subject_matches(
            &foreign,
            input,
            &transitions
        ));
    }
}

#[test]
fn authored_logical_source_advice_keeps_its_explicit_input_and_original_operands() {
    // Implementation contract: naming.source.authored-command-transition-advice
    // docs/design/analysis/name-resolution-proofs/authored-command-transition-advice.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input =
        crate::analyser::ResolvedAnalysisInput::new(profile, profile, context.clone(), config);
    for source in [
        "pick subject {default {puts before}}; interp alias {} pick {} switch -exact; pick subject {default {puts after}}",
        "pick subject {default {puts before}}; rename switch pick; pick subject {default {puts after}}",
        "::N::pick subject {default {puts before}}; namespace eval N {}; interp alias {} ::N::pick {} ::switch; ::N::pick subject {default {puts after}}",
    ] {
        let syntax =
            crate::registry_invocation::source_structure::OriginalSourceRegistryContext::capture(
                source,
                input.clone(),
            );
        let commands =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
        assert!(syntax.words(&commands[0]).is_none());
        let foreign_generation =
            context.with_command_store(context.commands().snapshot().shared_registry());
        let mut tokens = crate::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            config,
            commands.last().unwrap(),
        );
        syntax
            .retained_source_realm()
            .stamp_original_tokens(&mut tokens);
        assert!(
            syntax
                .retained_source_realm()
                .original_source_transition_advice(&foreign_generation, &tokens)
                .is_none()
        );
        // A rejected equivalent foreign generation cannot poison the
        // actual input's shared source-advice cache.
        let words = syntax
            .words(commands.last().unwrap())
            .expect("explicit Logical source transition advice");
        let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
            panic!("source purpose changed");
        };
        assert!(advice.original_head().native_input().is_none());
        assert!(advice.original_head().logical_input().is_some());
        assert_eq!(advice.logical_source_input(), Some(syntax.editing_input()));
        assert!(words.head_source().unwrap().input().is_none());
        assert!(!words.operands_preserve_source_lookup());
        assert!(!advice.matches_context(&foreign_generation));
        assert!(
            words
                .with_source_schema(&foreign_generation, |_| ())
                .is_none()
        );
        assert!(
            advice
                .lineage()
                .iter()
                .flat_map(|step| step.inputs())
                .all(|(_, input)| input.native_input().is_none())
        );
        assert!(
            words
                .source_script_bodies(&context)
                .iter()
                .any(|body| source.get(body.content_span().as_range()) == Some("puts after"))
        );
        assert!(
            words
                .with_source_schema(
                    &tcl_registry::model::ingress::context_for_profile(
                        tcl_dialect::DialectProfile::find("tcl9.0").unwrap()
                    ),
                    |_| ()
                )
                .is_none()
        );
    }
    for source in [
        "opaque; interp alias {} pick {} switch; interp alias {} pick {}; pick subject {default {puts deleted}}",
        "opaque; interp alias {} pick {} switch; proc pick {args} {}; pick subject {default {puts shadowed}}",
        "opaque; interp alias {} pick {} switch; unknown; pick subject {default {puts changed}}",
        "opaque; interp alias {} pick {} $target; pick subject {default {puts dynamic}}",
    ] {
        let syntax =
            crate::registry_invocation::source_structure::OriginalSourceRegistryContext::capture(
                source,
                input.clone(),
            );
        let commands =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
        assert!(syntax.words(commands.last().unwrap()).is_none(), "{source}");
    }
}

#[test]
fn conditional_declaration_memo_reuses_only_actual_owner_and_baseline() {
    use super::*;
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = tcl_lexer::LexerConfig::for_file_grammar(registry.profile().unwrap().grammar);
    let source = "rename $old decl\nproc kept {arg} {list $arg}";
    let bindings = crate::command_binding::SourceCommandBindings::analyse(source, config, registry);
    let owner = bindings.original_analysis_owner().unwrap();
    let seed = bindings.original_source_transition_seed().unwrap();
    let context = seed.source_context(registry).unwrap();
    let first = conditional_procedure_declaration_selections(owner, &seed, &context).unwrap();
    let second = conditional_procedure_declaration_selections(owner, &seed, &context).unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    let offset = u32::try_from(source.find("proc kept").unwrap()).unwrap();
    assert!(first.get(&offset).unwrap().is_some());
    let different_baseline = OriginalSourceTransitionSeed {
        baseline: Arc::new((*seed.baseline).clone()),
        ..seed.clone()
    };
    let separate =
        conditional_procedure_declaration_selections(owner, &different_baseline, &context).unwrap();
    assert!(!Arc::ptr_eq(&first, &separate));
    assert_eq!(first, separate);
    assert!(Arc::ptr_eq(
        &first,
        &conditional_procedure_declaration_selections(owner, &seed, &context).unwrap()
    ));
}

#[test]
fn conditional_declaration_memo_cannot_donate_to_foreign_source_or_unavailable_metadata() {
    use super::*;
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = tcl_lexer::LexerConfig::for_file_grammar(registry.profile().unwrap().grammar);
    let source = "rename $old decl\nproc kept {} {list retained}";
    let bindings = crate::command_binding::SourceCommandBindings::analyse(source, config, registry);
    let owner = bindings.original_analysis_owner().unwrap();
    let seed = bindings.original_source_transition_seed().unwrap();
    let context = seed.source_context(registry).unwrap();
    assert!(conditional_procedure_declaration_selections(owner, &seed, &context).is_some());
    let foreign = crate::command_binding::SourceCommandBindings::analyse(source, config, registry);
    assert!(
        conditional_procedure_declaration_selections(
            owner,
            &foreign.original_source_transition_seed().unwrap(),
            &context
        )
        .is_none()
    );
    let mut unavailable = seed.clone();
    Arc::make_mut(&mut unavailable.baseline).metadata_context =
        crate::registry_invocation::OwnedInvocationMetadataContext::Unavailable;
    assert!(conditional_procedure_declaration_selections(owner, &unavailable, &context).is_none());
}
#[test]
fn conditional_memo_does_not_retain_its_actual_analysis_owner() {
    use super::*;
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = tcl_lexer::LexerConfig::for_file_grammar(registry.profile().unwrap().grammar);
    let source = "rename $old decl\nproc kept {} {list retained}";
    let bindings = crate::command_binding::SourceCommandBindings::analyse(source, config, registry);
    let owner = Arc::clone(bindings.original_analysis_owner().unwrap());
    let seed = bindings.original_source_transition_seed().unwrap();
    let context = seed.source_context(registry).unwrap();
    let selected = conditional_procedure_declaration_selections(&owner, &seed, &context).unwrap();
    let weak = Arc::downgrade(&owner);
    let memo = owner.derived_memo();
    let memo_lifetime = Arc::downgrade(&memo);
    let equal = crate::command_binding::SourceCommandBindings::analyse(source, config, registry);
    assert!(!Arc::ptr_eq(
        &memo,
        &equal.original_analysis_owner().unwrap().derived_memo()
    ));
    drop(memo);
    drop(owner);
    drop(seed);
    drop(bindings);
    assert!(weak.upgrade().is_none());
    // Selected source syntax may outlive its analysis without owning it.
    assert!(!selected.is_empty());
    let _ = equal.original_analysis_owner().unwrap().derived_memo();
    assert!(memo_lifetime.upgrade().is_none());
}
