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
