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

//! Variables an iRules event sets that a later one may read indirectly.
//!
//! The connection scope matches the cells two handlers write and read. A link,
//! a computed name, an existence query or a procedure that reaches its
//! caller's frame reads no cell the later handler spells, so what is set for
//! it looked unused (#3393, #3397).

use std::collections::HashSet;

use tcl_binding::command_binding::ir::ProcedureId;
use tcl_binding::var_refs::command_subst_texts_with_config;
use tcl_registry::events::{EventLifecycleRelation, EventRegistry};
use tcl_registry::{ArgRole, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_syntax::naming::{is_bare_var_name, key_holder_and_tail};

use super::spelled_reads::{commands, spelled_names};
use crate::analyser::Analyser;
use crate::analyser::diagnostics::helpers::body_slice;

/// What a script may read without spelling it as a value.
#[derive(Default)]
struct Mentions {
    names: HashSet<String>,
    /// Whether it asks for every variable there is.
    all: bool,
    procedures: HashSet<String>,
}

impl Analyser {
    /// The variables the handler `id` sets that a later event may read so.
    pub(in crate::analyser::diagnostics) fn read_indirectly_later(
        &self,
        cu: &tcl_unit::api::CompilationUnit,
        id: &ProcedureId,
    ) -> HashSet<String> {
        let Some((scope, writer)) = cu
            .connection_scope
            .as_ref()
            .and_then(|scope| Some((scope, scope.handlers.get(id)?)))
        else {
            return HashSet::new();
        };
        let events = EventRegistry::build();
        let mut mentions = Mentions::default();
        for (reader_id, reader) in &scope.handlers {
            if reader_id == id
                || !matches!(
                    events.lifecycle_relation(&writer.event, &reader.event),
                    EventLifecycleRelation::InitialisationBeforeTraffic
                        | EventLifecycleRelation::MayPrecede
                )
            {
                continue;
            }
            if let Some((unit, procedure)) = cu
                .procedures
                .get(reader_id)
                .zip(cu.ir_module.procedures.get(reader_id))
            {
                let body = tcl_lexer::Span::new(procedure.body_offset, procedure.span.end());
                if let Some(body) = body_slice(&self.source, unit.abs_span(body)) {
                    self.collect_mentions(&body, &mut mentions, 0);
                }
            }
        }
        if mentions.all
            && let Some(unit) = cu.procedures.get(id)
        {
            mentions.names.extend(
                unit.ssa
                    .blocks
                    .values()
                    .flat_map(|block| &block.statements)
                    .flat_map(|statement| statement.defs.keys())
                    .map(|symbol| unit.ssa.var_name(*symbol).to_owned()),
            );
        }
        mentions.names
    }

    fn collect_mentions(&self, text: &str, mentions: &mut Mentions, depth: u32) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let registry = self.profile_registry();
        let registry = registry.facts();
        let config = self.lexer_config();
        for command in commands(text, config) {
            for word in &command.texts {
                for script in command_subst_texts_with_config(word, config) {
                    self.collect_mentions(&script, mentions, depth + 1);
                }
                self.follow_procedure(word, mentions, depth);
            }
            let Some((head, args)) = command.texts.split_first() else {
                continue;
            };
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let traits = registry.call_traits(head, &words);
            let links = traits.contains(Traits::CREATES_SCOPE_ALIAS);
            let role = |role| registry.arg_indices_for_role(head, &words, role);
            let mut read = role(ArgRole::VarRead);
            read.extend(role(ArgRole::VarCell));
            mentions.all |= read.is_empty() && traits.contains(Traits::INTROSPECTS_BY_NAME)
                || (0..words.len())
                    .filter(|index| links || read.contains(index))
                    .any(|index| words[index].contains(['$', '[']));
            let written = if links {
                Vec::new()
            } else {
                role(ArgRole::VarWrite)
            };
            for (index, word) in words.iter().enumerate() {
                if is_bare_var_name(word) && !written.contains(&index) {
                    mentions.names.insert((*word).to_owned());
                }
            }
            for index in registry.arg_indices_for_role(head, &words, ArgRole::Body) {
                if let Some(body) = words.get(index) {
                    self.collect_mentions(body, mentions, depth + 1);
                }
            }
        }
    }

    /// Adds what the procedure `word` may name reads of its caller's frame.
    fn follow_procedure(&self, word: &str, mentions: &mut Mentions, depth: u32) {
        let tail = |name: &str| key_holder_and_tail(name).1.to_owned();
        let word = tail(word);
        let bodies: Vec<_> = self
            .result
            .all_procs
            .iter()
            .filter(|(name, _)| tail(name) == word)
            .map(|(_, procedure)| procedure.body_span)
            .collect();
        if bodies.is_empty() || !mentions.procedures.insert(word) {
            return;
        }
        let registry = self.profile_registry();
        for body in bodies {
            let Some(text) = body_slice(&self.source, body) else {
                continue;
            };
            let mut called = Vec::new();
            for command in commands(&text, self.lexer_config()) {
                let Some(head) = command.texts.first() else {
                    continue;
                };
                if registry.facts().frame_effect(head).is_some() {
                    for word in &command.texts[1..] {
                        mentions
                            .names
                            .extend(spelled_names(word, self.lexer_config()));
                        self.collect_mentions(word, mentions, depth + 1);
                    }
                }
                called.extend(command.texts);
            }
            for word in called {
                self.follow_procedure(&word, mentions, depth);
            }
        }
    }
}
