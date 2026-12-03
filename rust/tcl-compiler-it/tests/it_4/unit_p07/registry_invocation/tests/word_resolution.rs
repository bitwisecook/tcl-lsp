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

//! Effective and registry words: alias composition, literals, compiled local names and dynamics.

use super::*;
use tcl_compiler::command_binding::ir::CommandTokens;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

#[test]
fn alias_composition_preserves_original_evaluation_and_inserted_origins() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let module = tcl_compiler::lowering::lower_to_ir(
        "interp alias {} inner {} list second\ninterp alias {} outer {} inner first\nouter $value",
        registry.facts(),
    );
    let tokens = module
        .top_level
        .statements
        .last()
        .unwrap()
        .tokens()
        .unwrap();
    let effective = effective_command_words(tokens).expect("alias has a unique target");
    assert_eq!(tokens.argv_texts, ["outer", "${value}"]);
    assert_eq!(
        effective
            .argument_spellings(&tokens.argv_texts[1..])
            .unwrap(),
        ["second", "first", "${value}"]
    );
    assert_eq!(
        effective.origins,
        [
            InvocationWordOrigin::ResolvedHead,
            InvocationWordOrigin::BindingPrefix(0),
            InvocationWordOrigin::BindingPrefix(1),
            InvocationWordOrigin::Written(1)
        ]
    );
    assert_eq!(effective.written_argument(0), None);
    assert_eq!(effective.written_argument(2), Some(0));
    assert!(matches!(
        effective.words.last(),
        Some(WordExpr::Variable { .. })
    ));
    assert!(matches!(
        effective.words[1].source().provenance,
        tcl_source::words::Provenance::Opaque
    ));
}

#[test]
fn document_target_composes_arguments_without_registry_semantics() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let source = "proc custom {prefix value} {return $value}\ninterp alias {} invoke {} custom FIXED\ninvoke $value";
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse(
        source,
        config,
        registry.facts(),
    );
    let segment = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
        .pop()
        .unwrap();
    let tokens =
        CommandTokens::from_segmented(&tcl_lexer::SourceMap::new(source), config, &segment)
            .with_source_binding(bindings.invocation_at_source("invoke", segment.span.start()));
    let effective =
        effective_command_words(&tokens).expect("unique document procedure through alias");
    assert_eq!(
        tokens
            .source_binding()
            .unwrap()
            .proved_target()
            .unwrap()
            .command,
        "::custom"
    );
    assert_eq!(
        effective
            .argument_spellings(&tokens.argv_texts[1..])
            .unwrap(),
        ["FIXED", "${value}"]
    );
    assert_eq!(effective.written_argument(0), None);
    assert_eq!(effective.written_argument(1), Some(0));
    assert!(
        resolved_tokens_invocation(registry.facts(), Some(test_context()), &tokens).is_none(),
        "composing a document callee is not registry implementation proof"
    );
}

#[test]
fn literal_words_materialise_registry_transition_facts() {
    crate::install_surfaces();
    let words = [literal("global"), literal("::shared")];
    let resolution = resolve_word_exprs(
        CommandRegistry::build_default().facts(),
        Some(test_context()),
        &words,
    )
    .expect("literal command has a registry outcome");

    let RegistryInvocationResolution::Resolved(facts) = resolution else {
        panic!("literal global must resolve");
    };
    let transitions = facts
        .state_transitions
        .declared()
        .expect("global declares transition facts");
    assert!(matches!(
        transitions.facts(),
        [fact]
            if matches!(
                &fact.transition,
                StateTransition::VariableCellAlias(alias)
                    if alias.local.literal() == Some("shared")
                        && alias.local.argument_index() == Some(0)
            )
    ));
}

#[test]
fn dynamic_and_expanded_words_never_become_literal_registry_values() {
    crate::install_surfaces();
    let dynamic = [
        literal("global"),
        WordExpr::Variable {
            spelling: "$name".to_owned(),
            source: SourceSite::source(tcl_lexer::Span::new(0, 0)),
        },
    ];
    let RegistryInvocationResolution::Resolved(dynamic_facts) = resolve_word_exprs(
        CommandRegistry::build_default().facts(),
        Some(test_context()),
        &dynamic,
    )
    .expect("dynamic global has a registry outcome") else {
        panic!("literal global head resolves");
    };
    assert!(
        dynamic_facts
            .state_transitions
            .declared()
            .expect("global declares transition facts")
            .facts()
            .iter()
            .any(|fact| matches!(fact.transition, StateTransition::Widen(_)))
    );

    let expanded = [
        literal("proc"),
        literal("p"),
        WordExpr::Expand {
            source: SourceSite::source(tcl_lexer::Span::new(0, 0)),
            word: Box::new(WordExpr::Opaque {
                text: "args".to_owned(),
                source: SourceSite::opaque(tcl_lexer::Span::new(0, 0)),
                reason: WordOpacity::LossySnapshot,
            }),
        },
        literal("body"),
    ];
    let RegistryInvocationResolution::Resolved(expanded_facts) = resolve_word_exprs(
        CommandRegistry::build_default().facts(),
        Some(test_context()),
        &expanded,
    )
    .expect("expanded proc has a registry outcome") else {
        panic!("literal proc head resolves");
    };
    assert!(
        expanded_facts
            .state_transitions
            .declared()
            .expect("proc declares transition facts")
            .facts()
            .iter()
            .all(|fact| !matches!(fact.transition, StateTransition::CommandBinding(_)))
    );
}

#[test]
fn dynamic_head_stays_typed_unresolved() {
    crate::install_surfaces();
    let words = [WordExpr::Variable {
        spelling: "$command".to_owned(),
        source: SourceSite::source(tcl_lexer::Span::new(0, 0)),
    }];
    assert!(matches!(
        resolve_word_exprs(
            CommandRegistry::build_default().facts(),
            Some(test_context()),
            &words,
        ),
        Ok(RegistryInvocationResolution::Unresolved(
            OwnedInvocationResolutionUnresolved::ComputedHead {
                word_kind: InvocationWordKind::Dynamic,
            }
        ))
    ));
}
