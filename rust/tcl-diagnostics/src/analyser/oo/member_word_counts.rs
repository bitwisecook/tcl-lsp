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

//! Malformed `TclOO` definitions (#2606): members called with the wrong
//! number of words, and definition words that are neither a member nor a
//! command.

use std::borrow::Cow;

use tcl_binding::signature_scan::types::SignatureCommandLookup;
use tcl_dialect::model::surface_admits;
use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::RuntimeBacking;
use tcl_registry::definer::{
    DefinerFamily, DefinitionBodyGrammar, MemberKind, TclOoDefinitionSide,
};
use tcl_registry::hooks::AnalyserHookId;
use tcl_syntax::naming;

use super::super::diagnostics::{ExcessArgs, arity_verdict};
use super::super::state::Analyser;
use super::super::utils::full_word_span;
use super::definition_body::expand_wrapper_block_members;

impl Analyser {
    /// `texts` with each shortened member word (`meth`) spelled in full, for
    /// readers of the exact grammar. Data words stay as written.
    pub(in super::super) fn canonical_definition_words<'a>(
        &self,
        (grammar, mut side): (&DefinitionBodyGrammar, TclOoDefinitionSide),
        texts: &'a [String],
    ) -> Cow<'a, [String]> {
        let context = self.analysis_context();
        let dialect = context.context().authoring_query();
        let mut words = Cow::Borrowed(texts);
        for (at, word) in texts.iter().enumerate() {
            let Some(member) = grammar.definition_member(word, side, Some(dialect)) else {
                break;
            };
            if member.keyword != word {
                member.keyword.clone_into(&mut words.to_mut()[at]);
            }
            if member.kind != MemberKind::Wrapper {
                break;
            }
            side = side.wrapped_by(member);
        }
        words
    }

    /// E002, E003 or E005 for one member call (`texts[0]` is the keyword),
    /// where the registry pins its word count. A wrapper's prefix form (`self
    /// method m {}`) counts the wrapped member. A member that this release
    /// lacks is left to its W002, and a `{*}` word leaves the count unknown.
    pub(super) fn check_definition_member_word_count(
        &mut self,
        (grammar, mut side): (&DefinitionBodyGrammar, TclOoDefinitionSide),
        texts: &[String],
        argv: &[Token],
    ) {
        if argv.iter().any(|token| self.word_is_expanded(*token)) {
            return;
        }
        let counted = {
            let context = self.analysis_context();
            let dialect = context.context().authoring_query();
            let mut selected = None;
            for (at, keyword) in texts.iter().enumerate() {
                let Some(member) = grammar
                    .definition_member(keyword, side, Some(dialect))
                    .filter(|member| {
                        member
                            .surface
                            .is_none_or(|surface| surface_admits(surface, Some(&dialect)))
                    })
                else {
                    return;
                };
                if member.kind != MemberKind::Wrapper {
                    selected = member
                        .counted_words_in(&texts[at + 1..], Some(dialect))
                        .map(|counted| (at, counted));
                    break;
                }
                side = side.wrapped_by(member);
            }
            selected
        };
        let Some((at, counted)) = counted else {
            return;
        };
        let (Some(&head), Some(arguments)) = (argv.get(at), argv.get(at + 1..)) else {
            return;
        };
        let max = usize::from(counted.arity.max);
        let end = |token: Token| full_word_span(token, &self.source).end();
        let excess = counted.indices.get(max).and_then(|&first| {
            let first = arguments.get(first)?;
            let last = arguments.get(*counted.indices.last()?)?;
            let kept = max
                .checked_sub(1)
                .and_then(|kept| arguments.get(*counted.indices.get(kept)?));
            Some(ExcessArgs {
                span: Span::new(first.span.start(), end(*last)),
                delete_from: end(kept.copied().unwrap_or(head)),
            })
        });
        let verdict = arity_verdict(
            &texts[at],
            counted.arity,
            counted.indices.len(),
            false,
            head.span,
            excess,
            None,
        );
        self.result.diagnostics.extend(verdict);
    }

    /// Count the member that `oo::define C method …` or `oo::objdefine o …`
    /// spells as separate words. The body walker counts a braced script.
    pub(in super::super) fn check_inline_definition_word_count(
        &mut self,
        cmd_name: &str,
        args: &[String],
        arg_tokens: &[Token],
    ) {
        let (Some(texts), Some(tokens)) = (args.get(1..), arg_tokens.get(1..)) else {
            return;
        };
        let side = match self.resolve_analyser_hook(cmd_name, args) {
            Some(AnalyserHookId::OoDefine) => TclOoDefinitionSide::Class,
            Some(AnalyserHookId::OoObjdefine) => TclOoDefinitionSide::Object,
            _ => return,
        };
        if texts.is_empty()
            || (texts.len() == 1
                && tokens
                    .first()
                    .is_none_or(|word| word.kind == TokenType::Str))
            || self.command_dialect_disabled(cmd_name)
        {
            return;
        }
        let Some(grammar) = self
            .definition_grammar(cmd_name)
            .filter(|grammar| grammar.family == DefinerFamily::TclOo)
        else {
            return;
        };
        let block = expand_wrapper_block_members(
            &self.source,
            grammar,
            &self.canonical_definition_words((grammar, side), texts),
            tokens,
            self.file_lexer_config(),
        );
        if let Some(members) = block {
            for (texts, tokens) in &members {
                self.check_definition_member_word_count((grammar, side), texts, tokens);
            }
        } else {
            self.check_definition_member_word_count((grammar, side), texts, tokens);
        }
    }

    /// Record a definition word that is no member as a command call, so W123
    /// reports a misspelt keyword.
    ///
    /// Tcl runs a definition script in the definer's own namespace and then
    /// falls back to the global one, so `puts hi` works in a class body. A
    /// procedure with this tail in another namespace leaves the word alone:
    /// `proc ::oo::define::kw` is how a definition keyword is added. So does a
    /// class made by a user's metaclass, whose constructor may not run
    /// `oo::define`.
    pub(in super::super) fn record_definition_script_command(
        &mut self,
        (grammar, side): (&DefinitionBodyGrammar, TclOoDefinitionSide),
        (name, token): (&str, Token),
        metaclass: &str,
    ) {
        let rooted = naming::unroot_rooted_key(name).is_some();
        let is_member = {
            let context = self.analysis_context();
            let dialect = context.context().authoring_query();
            grammar
                .definition_member(name, side, Some(dialect))
                .is_some()
        };
        if grammar.family != DefinerFamily::TclOo
            || is_member
            || name.is_empty()
            || naming::is_dynamic_word(name)
            || (naming::key_tail(name) != name && !rooted)
            || !(metaclass.is_empty()
                || self
                    .registry
                    .as_deref()
                    .is_some_and(|registry| registry.get(metaclass).is_some()))
        {
            return;
        }
        let global = naming::normalise_qualified_name(name);
        if !rooted
            && self
                .result
                .all_procs
                .keys()
                .any(|known| *known != global && naming::key_tail(known) == name)
        {
            return;
        }
        self.push_command_reference_with_policy(
            name.to_owned(),
            token.span,
            global,
            None,
            false,
            SignatureCommandLookup::ConsumedName {
                invocation_offset: self.definer_offset,
            },
        );
    }

    /// Whether an inline definition word shortens a global command. After its
    /// own words, `oo::define C pu hi` tries those of the global namespace and
    /// runs `puts`; a definition script does not.
    pub(in super::super) fn definition_word_shortens_a_command(&self, word: &str) -> bool {
        let context = self.analysis_context();
        let facts = context.commands().facts();
        let shortens = |name: &str| {
            let name = naming::unroot_rooted_key(name).unwrap_or(name);
            name.starts_with(word) && naming::key_tail(name) == name
        };
        facts.command_names().any(|name| {
            shortens(name)
                && facts.declares_command_at_rooted_key(&naming::normalise_qualified_name(name))
                && tcl_registry::registry::spec_packs_of(name)
                    .iter()
                    .any(|pack| matches!(*pack, "tcl" | "stdlib"))
                && context
                    .context()
                    .resolve_spec(facts, name)
                    .is_some_and(|spec| {
                        spec.runtime_backing != RuntimeBacking::None
                            && spec.required_package.is_none()
                            && spec.tcllib_package.is_none()
                    })
        }) || self.result.all_procs.keys().any(|name| shortens(name))
    }

    fn word_is_expanded(&self, token: Token) -> bool {
        self.source
            .get(..token.span.start() as usize)
            .is_some_and(|before| before.ends_with("{*}"))
    }
}
