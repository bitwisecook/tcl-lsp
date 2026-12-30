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

//! Shared compiler adapter from semantic source words to registry facts.
//!
//! The registry must only receive a Tcl word's evaluated value when the
//! semantic IR proves it literal. This module centralises that conversion for
//! every common compiler pass: executable IR, memory SSA, and later shared
//! analyses all resolve exactly the same structured [`WordExpr`] facts under
//! an explicitly supplied [`SemanticContext`] — the resolved environment the
//! document is assisted under (redesign §11.2 D1).

use tcl_dialect::EscapeSyntax;
use tcl_registry::model::semantic::{SemanticContext, resolve_structured_invocation_in_context};
use tcl_registry::{
    CommandRegistry, InvocationFacts, InvocationResolutionUnresolved, InvocationWord,
    InvocationWordKind, InvocationWords,
};

use crate::ir::{CommandTokens, WordExpr, WordPart};
use crate::segmenter::SegmentedCommand;
use tcl_syntax::word_rules::WordValueRules;

/// Owned source-aware word fact for callers that must decode a static Tcl
/// word before lending it to the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectiveInvocationWord {
    /// A Tcl value proven static after applying the active escape syntax.
    Literal(String),
    /// One argv word produced by substitution, or one whose escapes the
    /// releases the file may run under read apart
    /// ([`tcl_lexer::LexerConfig::read_escapes`]).
    Dynamic,
    /// An expansion with an unknown resulting argv length.
    Expanded,
    /// A compatibility/recovery word whose source meaning is unavailable.
    Opaque,
}

/// Whether a source word may name a compiled local-variable slot.
///
/// This is deliberately stricter than [`EffectiveInvocationWord`]: a bare
/// word with backslash processing has a static *value*, but C Tcl still emits
/// the stack form for it and does not intern that value in the LVT.  Braced
/// and quoted/plain text words whose spelling needs no backslash processing
/// retain the direct-name form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompiledLocalNameWord {
    /// The source form is eligible for a direct local-name opcode.
    Direct,
    /// The word must be evaluated or decoded before it can name a variable.
    Stack,
}

/// Classify one source word for bytecode local-name selection.
///
/// The word-parts owner has already retained substitution and raw backslash
/// facts in [`WordExpr`].  Consumers must ask this adapter rather than infer
/// source provenance from compatibility argv text.  In particular, `{p\\x}`
/// is direct (the backslash is part of the name), while bare `p\\x` is stack
/// (the backslash is decoded before lookup).
#[must_use]
pub fn compiled_local_name_word(word: &WordExpr) -> CompiledLocalNameWord {
    match word {
        WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } => CompiledLocalNameWord::Direct,
        WordExpr::Template { parts, .. }
            if parts.iter().all(
                |part| matches!(part, WordPart::Text { text, .. } if !text.contains('\\')),
            ) =>
        {
            // A quoted literal reaches this arm: grouping quotes are outside
            // its text parts, while a quoted backslash remains in one.
            CompiledLocalNameWord::Direct
        }
        WordExpr::Variable { .. }
        | WordExpr::CommandSubstitution { .. }
        | WordExpr::Template { .. }
        | WordExpr::Expand { .. }
        | WordExpr::Opaque { .. } => CompiledLocalNameWord::Stack,
    }
}

/// Return the evaluated name for a source word eligible for a compiled local
/// opcode. The same source owner supplies both the eligibility decision and
/// the literal value so brace grouping cannot reach an opcode as data.
#[must_use]
pub fn compiled_local_name_value(
    word: &WordExpr,
    escapes: EscapeSyntax,
    word_rules: WordValueRules,
) -> Option<String> {
    if compiled_local_name_word(word) != CompiledLocalNameWord::Direct {
        return None;
    }
    let config = tcl_lexer::LexerConfig {
        escapes,
        // dialect-drift-ok: a direct word holds no escape, so only `escapes`, the caller's, is read.
        ..tcl_lexer::LexerConfig::default()
    };
    match effective_invocation_word(word, &config, word_rules) {
        EffectiveInvocationWord::Literal(value) => Some(value),
        EffectiveInvocationWord::Dynamic
        | EffectiveInvocationWord::Expanded
        | EffectiveInvocationWord::Opaque => None,
    }
}

impl EffectiveInvocationWord {
    /// Lend this owned fact to the registry's allocation-free vocabulary.
    #[must_use]
    pub fn as_registry_word(&self) -> InvocationWord<'_> {
        match self {
            Self::Literal(value) => InvocationWord::Literal(value),
            Self::Dynamic => InvocationWord::Dynamic,
            Self::Expanded => InvocationWord::Expanded,
            Self::Opaque => InvocationWord::Opaque,
        }
    }
}

/// An owned, target-neutral result from registry invocation resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryInvocationResolution {
    /// The registry selected complete common facts for the invocation.
    Resolved(Box<InvocationFacts>),
    /// The command head could not safely select a registry descriptor.
    Unresolved(OwnedInvocationResolutionUnresolved),
}

/// A typed unresolved command-head outcome retained across the registry's
/// borrowing boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnedInvocationResolutionUnresolved {
    /// The command head was substituted, expanded, or opaque.
    ComputedHead {
        /// Source-word knowledge that prevented registry lookup.
        word_kind: InvocationWordKind,
    },
    /// A literal head was absent for the explicitly selected dialect profile.
    UnknownLiteralHead {
        /// Literal source spelling consulted in the registry.
        spelling: String,
    },
}

impl OwnedInvocationResolutionUnresolved {
    fn from_registry(unresolved: InvocationResolutionUnresolved<'_>) -> Self {
        match unresolved {
            InvocationResolutionUnresolved::ComputedHead { word_kind } => {
                Self::ComputedHead { word_kind }
            }
            InvocationResolutionUnresolved::UnknownLiteralHead { spelling } => {
                Self::UnknownLiteralHead {
                    spelling: spelling.to_owned(),
                }
            }
        }
    }
}

/// Why no registry invocation outcome could be constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryInvocationDecline {
    /// The semantic word sequence contained no command head.
    MissingCommandHead,
    /// The registry violated its structured-resolution contract by producing
    /// neither a resolved invocation nor an unresolved reason.
    IncompleteResolution,
}

/// Convert one compiler source word to the registry's value-conservative
/// invocation vocabulary.
///
/// Literal and braced-literal words expose their Tcl value. Substitutions and
/// compound templates contribute exactly one argv word but never expose their
/// source spelling as a value. Expansion keeps only its argv-shape fact, and
/// compatibility recovery remains opaque.
#[must_use]
pub fn invocation_word(word: &WordExpr) -> InvocationWord<'_> {
    match word {
        WordExpr::Literal { text, .. } | WordExpr::BracedLiteral { text, .. } => {
            InvocationWord::Literal(text)
        }
        WordExpr::Variable { .. }
        | WordExpr::CommandSubstitution { .. }
        | WordExpr::Template { .. } => InvocationWord::Dynamic,
        WordExpr::Expand { .. } => InvocationWord::Expanded,
        WordExpr::Opaque { .. } => InvocationWord::Opaque,
    }
}

/// The name `word` spells as a command head, quoted or not. A template with
/// escapes in it stays computed.
#[must_use]
pub(crate) fn literal_head(word: &WordExpr) -> Option<&str> {
    match word {
        WordExpr::Template {
            parts,
            rejected: None,
            ..
        } => match parts.as_slice() {
            [WordPart::Text { text, .. }] if !text.contains('\\') => Some(text),
            _ => None,
        },
        _ => match invocation_word(word) {
            InvocationWord::Literal(text) => Some(text),
            _ => None,
        },
    }
}

/// Evaluate the statically-known portion of a source word as the target reads
/// it ([`tcl_lexer::LexerConfig::read_escapes`]). Braced words keep their
/// backslashes except for the dialect-defined line-continuation collapse.
#[must_use]
pub fn effective_invocation_word(
    word: &WordExpr,
    config: &tcl_lexer::LexerConfig,
    word_rules: WordValueRules,
) -> EffectiveInvocationWord {
    match word {
        WordExpr::Literal { text, .. } => EffectiveInvocationWord::Literal(text.clone()),
        WordExpr::BracedLiteral { text, .. } => {
            EffectiveInvocationWord::Literal(word_rules.collapse_braced_word(text).into_owned())
        }
        WordExpr::Template { parts, .. }
            if parts
                .iter()
                .all(|part| matches!(part, WordPart::Text { .. })) =>
        {
            let raw: String = parts
                .iter()
                .map(|part| match part {
                    WordPart::Text { text, .. } => text.as_str(),
                    _ => unreachable!("guard admits text parts only"),
                })
                .collect();
            config
                .read_escapes(&raw)
                .map_or(EffectiveInvocationWord::Dynamic, |value| {
                    EffectiveInvocationWord::Literal(value.into_owned())
                })
        }
        WordExpr::Variable { .. }
        | WordExpr::CommandSubstitution { .. }
        | WordExpr::Template { .. } => EffectiveInvocationWord::Dynamic,
        WordExpr::Expand { .. } => EffectiveInvocationWord::Expanded,
        WordExpr::Opaque { .. } => EffectiveInvocationWord::Opaque,
    }
}

/// Convert a command-token snapshot into source-aware effective argv facts.
#[must_use]
pub fn effective_command_arguments(
    tokens: &CommandTokens,
    config: &tcl_lexer::LexerConfig,
    word_rules: WordValueRules,
) -> Vec<EffectiveInvocationWord> {
    tokens
        .words()
        .get(1..)
        .unwrap_or_default()
        .iter()
        .map(|word| effective_invocation_word(word, config, word_rules))
        .collect()
}

/// Project the runtime argument words of a call with literal argument
/// expansions. A computed expansion or a malformed expansion list leaves
/// the argv layout unavailable. The command head must be a fixed word.
pub(crate) fn expanded_command_arguments(
    tokens: &CommandTokens,
    config: &tcl_lexer::LexerConfig,
) -> Option<Vec<EffectiveInvocationWord>> {
    if !tokens.has_argument_expansion() {
        return None;
    }
    let (head, args) = tokens.words().split_first()?;
    let rules = WordValueRules::from_config(config);
    if !matches!(
        effective_invocation_word(head, config, rules),
        EffectiveInvocationWord::Literal(_)
    ) {
        return None;
    }

    let mut expanded = Vec::new();
    for arg in args {
        if let WordExpr::Expand { word, .. } = arg {
            expanded.extend(
                expanded_literal_word(word, config)?
                    .into_iter()
                    .map(EffectiveInvocationWord::Literal),
            );
        } else {
            expanded.push(effective_invocation_word(arg, config, rules));
        }
    }
    Some(expanded)
}

/// Decode the word inside an expansion and split its value as a Tcl list.
pub(crate) fn expanded_literal_word(
    word: &WordExpr,
    config: &tcl_lexer::LexerConfig,
) -> Option<Vec<String>> {
    let rules = WordValueRules::from_config(config);
    let EffectiveInvocationWord::Literal(value) = effective_invocation_word(word, config, rules)
    else {
        return None;
    };
    Some(
        rules
            .split_list(&value)
            .ok()?
            .into_iter()
            .map(std::borrow::Cow::into_owned)
            .collect(),
    )
}

/// Borrow source-aware post-head words from a segmented command.
///
/// The segmenter's compatibility text is still the literal value bridge for
/// callers that do not need escape decoding. Its lossless fragment list is
/// what prevents a `$word` / `[command]` / `{*}word` from becoming a literal
/// option or operand during a registry query, while retaining the distinct
/// safe shape of `prefix-$word`: it remains dynamic as a value but cannot
/// start a leading option.
#[must_use]
pub fn segmented_command_arguments(command: &SegmentedCommand) -> Vec<InvocationWord<'_>> {
    command
        .texts
        .iter()
        .enumerate()
        .skip(1)
        .map(|(index, text)| {
            if command
                .expand_word
                .as_ref()
                .and_then(|markers| markers.get(index))
                == Some(&true)
            {
                return InvocationWord::Expanded;
            }
            let Some(fragments) = command.word_fragments.get(index) else {
                return InvocationWord::Opaque;
            };
            if fragments.iter().any(|fragment| {
                matches!(
                    fragment.token.kind,
                    tcl_lexer::TokenType::Var | tcl_lexer::TokenType::Cmd
                )
            }) {
                // A non-empty literal prefix before the first substitution
                // proves the evaluated word cannot begin with `-`. Keep that
                // narrower source fact so option-dependent descriptors may
                // still locate its positional embedded language; it is never
                // exposed as a literal value to registry hooks.
                let literal_prefix = fragments
                    .iter()
                    .take_while(|fragment| {
                        !matches!(
                            fragment.token.kind,
                            tcl_lexer::TokenType::Var | tcl_lexer::TokenType::Cmd
                        )
                    })
                    .map(|fragment| fragment.text.as_str())
                    .collect::<String>();
                // `word_piece` retains a quoted word's opening quote in an
                // empty leading `Esc` fragment, and a leading backslash can
                // decode to `-`; neither proves a non-option value. Every
                // other direct first character is stable under Tcl word
                // substitution.
                let proves_non_option = literal_prefix
                    .chars()
                    .next()
                    .is_some_and(|first| !matches!(first, '-' | '\\' | '"'));
                if proves_non_option {
                    InvocationWord::DynamicNonOption
                } else {
                    InvocationWord::Dynamic
                }
            } else {
                InvocationWord::Literal(text)
            }
        })
        .collect()
}

/// Resolve semantic source words through the registry in `context`.
///
/// The borrowed registry resolution is materialised immediately into owned
/// facts or an owned typed unresolved outcome, making this suitable for
/// common IR and analysis state.
///
/// `context` is `None` for a caller that carries no environment (a unit
/// harness, a shape-only query); the selection is then dialect-blind, exactly
/// as the retired `None` argument behaved.
pub fn resolve_word_exprs(
    registry: &CommandRegistry,
    context: Option<SemanticContext>,
    words: &[WordExpr],
) -> Result<RegistryInvocationResolution, RegistryInvocationDecline> {
    let Some((head, arguments)) = words.split_first() else {
        return Err(RegistryInvocationDecline::MissingCommandHead);
    };
    let arguments: Vec<_> = arguments.iter().map(invocation_word).collect();
    let resolution = resolve_structured_invocation_in_context(
        registry,
        context,
        InvocationWords::structured(invocation_word(head), &arguments),
    );
    if let Some(resolved) = resolution.resolved() {
        return Ok(RegistryInvocationResolution::Resolved(Box::new(
            resolved.facts(),
        )));
    }
    let Some(unresolved) = resolution.unresolved() else {
        return Err(RegistryInvocationDecline::IncompleteResolution);
    };
    Ok(RegistryInvocationResolution::Unresolved(
        OwnedInvocationResolutionUnresolved::from_registry(unresolved),
    ))
}

/// Resolve a source command-token snapshot through the registry.
///
/// [`CommandTokens::words`] is the compiler's canonical ordered source-word
/// representation. This adapter never falls back to the lossy argv text
/// arrays, so dynamic words cannot become accidental literal command or
/// subcommand values.
pub fn resolve_command_tokens(
    registry: &CommandRegistry,
    context: Option<SemanticContext>,
    tokens: &CommandTokens,
) -> Result<RegistryInvocationResolution, RegistryInvocationDecline> {
    resolve_word_exprs(registry, context, tokens.words())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_registry::{StateTransition, TransitionSubject};

    use crate::ir::{SourceSite, WordOpacity};
    use crate::segmenter::segment_commands;

    fn test_context() -> SemanticContext {
        SemanticContext::for_environment("tcl8.6")
    }

    fn literal(text: &str) -> WordExpr {
        WordExpr::Literal {
            text: text.to_owned(),
            source: SourceSite::source(tcl_lexer::Span::new(0, 0)),
        }
    }

    #[test]
    fn literal_words_materialise_registry_transition_facts() {
        let words = [literal("global"), literal("::shared")];
        let resolution = resolve_word_exprs(
            &CommandRegistry::build_default(),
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
                        if alias.local == TransitionSubject::Literal("shared".to_owned())
                )
        ));
    }

    #[test]
    fn segmented_arguments_preserve_a_static_non_option_template_prefix() {
        let command = segment_commands("regexp \"abc$part.*\" $subject\n")
            .into_iter()
            .next()
            .expect("one command");
        assert_eq!(
            segmented_command_arguments(&command),
            vec![InvocationWord::DynamicNonOption, InvocationWord::Dynamic],
            "the first template remains dynamic but cannot be a leading option"
        );
    }

    #[test]
    fn effective_words_keep_braces_and_decode_bare_escapes() {
        let source = SourceSite::source(tcl_lexer::Span::new(0, 0));
        assert_eq!(
            effective_invocation_word(
                &WordExpr::Template {
                    parts: vec![WordPart::Text {
                        text: r"\x32".to_owned(),
                        source: source.clone()
                    }],
                    source: source.clone(),
                    rejected: None,
                },
                &tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
                WordValueRules::TCL,
            ),
            EffectiveInvocationWord::Literal("2".to_owned())
        );
        assert_eq!(
            effective_invocation_word(
                &WordExpr::BracedLiteral {
                    text: r"\x32".to_owned(),
                    source
                },
                &tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
                WordValueRules::TCL,
            ),
            EffectiveInvocationWord::Literal(r"\x32".to_owned())
        );
    }

    /// `\x4142` is `B` to tclsh 8.4.20 and 8.5.19 and `A42` from 8.6.18: a
    /// file that names no release passes no one value for it, where one that
    /// names 8.6 passes `A42`.
    #[test]
    fn effective_words_read_apart_escapes_as_dynamic() {
        let source = SourceSite::source(tcl_lexer::Span::new(0, 0));
        let word = WordExpr::Template {
            parts: vec![WordPart::Text {
                text: r"\x4142".to_owned(),
                source: source.clone(),
            }],
            source,
            rejected: None,
        };
        let read = |dialect| {
            effective_invocation_word(
                &word,
                &tcl_lexer::LexerConfig::for_dialect(dialect),
                WordValueRules::TCL,
            )
        };
        assert_eq!(read("tcl"), EffectiveInvocationWord::Dynamic);
        assert_eq!(
            read("tcl8.6"),
            EffectiveInvocationWord::Literal("A42".to_owned())
        );
        assert_eq!(
            read("tcl8.4"),
            EffectiveInvocationWord::Literal("B".to_owned())
        );
    }

    #[test]
    fn compiled_local_name_requires_a_direct_source_word() {
        let source = SourceSite::source(tcl_lexer::Span::new(0, 0));
        let raw_braced = WordExpr::BracedLiteral {
            text: r"p\x75b".to_owned(),
            source: source.clone(),
        };
        let bare_escape = WordExpr::Template {
            parts: vec![WordPart::Text {
                text: r"p\x75b".to_owned(),
                source: source.clone(),
            }],
            source: source.clone(),
            rejected: None,
        };
        let quoted_plain = WordExpr::Template {
            parts: vec![WordPart::Text {
                text: "pub".to_owned(),
                source: source.clone(),
            }],
            source: source.clone(),
            rejected: None,
        };
        let dynamic = WordExpr::Variable {
            spelling: "$name".to_owned(),
            source: source.clone(),
        };

        assert_eq!(
            compiled_local_name_word(&raw_braced),
            CompiledLocalNameWord::Direct,
            "braces preserve the backslash as part of the variable name"
        );
        assert_eq!(
            compiled_local_name_value(
                &WordExpr::BracedLiteral {
                    text: "{zz}".to_owned(),
                    source: source.clone(),
                },
                EscapeSyntax::Tcl90,
                WordValueRules::TCL,
            ),
            Some("{zz}".to_owned()),
            "the source owner removes only the grouping brace pair"
        );
        assert_eq!(
            compiled_local_name_word(&bare_escape),
            CompiledLocalNameWord::Stack,
            "bare escapes decode before variable lookup"
        );
        assert_eq!(
            compiled_local_name_word(&quoted_plain),
            CompiledLocalNameWord::Direct,
            "quotes group a direct name without backslash processing"
        );
        assert_eq!(
            compiled_local_name_word(&dynamic),
            CompiledLocalNameWord::Stack
        );
    }

    #[test]
    fn compiled_local_name_collapses_only_braced_continuations() {
        let source = SourceSite::source(tcl_lexer::Span::new(0, 0));
        let continuation = WordExpr::BracedLiteral {
            text: "p\\\n  ub".to_owned(),
            source: source.clone(),
        };
        let raw_escape = WordExpr::BracedLiteral {
            text: r"p\x75b".to_owned(),
            source,
        };

        assert_eq!(
            compiled_local_name_value(&continuation, EscapeSyntax::Tcl90, WordValueRules::TCL),
            Some("p ub".to_owned())
        );
        assert_eq!(
            compiled_local_name_value(&raw_escape, EscapeSyntax::Tcl90, WordValueRules::TCL),
            Some(r"p\x75b".to_owned())
        );
    }

    #[test]
    fn dynamic_and_expanded_words_never_become_literal_registry_values() {
        let dynamic = [
            literal("global"),
            WordExpr::Variable {
                spelling: "$name".to_owned(),
                source: SourceSite::source(tcl_lexer::Span::new(0, 0)),
            },
        ];
        let RegistryInvocationResolution::Resolved(dynamic_facts) = resolve_word_exprs(
            &CommandRegistry::build_default(),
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
            &CommandRegistry::build_default(),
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
        let words = [WordExpr::Variable {
            spelling: "$command".to_owned(),
            source: SourceSite::source(tcl_lexer::Span::new(0, 0)),
        }];
        assert!(matches!(
            resolve_word_exprs(
                &CommandRegistry::build_default(),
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
}
