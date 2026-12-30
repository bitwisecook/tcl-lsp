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

//! Class members that a definition adds where the walk cannot read them.

use crate::analyser::state::Analyser;
use rustc_hash::FxHashSet;
use tcl_lexer::TokenType;
use tcl_registry::definer::{MemberKind, TclOoDefinitionSide};
use tcl_registry::hooks::AnalyserHookId;
use tcl_source::segment::SegmentedCommand;
use tcl_syntax::naming::is_dynamic_word;

/// What the `oo::define` calls of a document add beyond the class records.
#[derive(Debug, Default)]
pub(in crate::analyser) struct UnreadMembers {
    /// `oo::define $cls $body`: any class may have any method.
    any_class: bool,
    /// `oo::define C method $name …`: these classes may have any method.
    classes: FxHashSet<String>,
    /// `oo::define $cls method red …`: any class may have these methods.
    names: FxHashSet<String>,
}

/// What one definition call adds.
enum Added {
    Nothing,
    Names(Vec<String>),
    Unknown,
}

impl UnreadMembers {
    pub(super) fn may_add_to(&self, class: &str) -> bool {
        self.any_class || self.classes.contains(class)
    }

    pub(super) fn may_name(&self, method: &str) -> bool {
        self.any_class || self.names.contains(method)
    }
}

impl Analyser {
    pub(super) fn unread_class_members(&self) -> UnreadMembers {
        let mut unread = UnreadMembers::default();
        for call in &self.result.command_invocations {
            let source = self
                .head_identities
                .invocation_at_source("", call.range.start());
            let Some((command, _)) = source.original_recorded_command() else {
                continue;
            };
            self.read_definition_call(&command, 0, &mut unread);
        }
        unread
    }

    /// Adds what one command defines. The walk records no calls in the body of
    /// `oo::define C constructor {} BODY`, so its commands are read from the text.
    fn read_definition_call(
        &self,
        command: &SegmentedCommand,
        depth: u32,
        unread: &mut UnreadMembers,
    ) {
        if tcl_source::limits::MAX_SOURCE_NEST_DEPTH.exceeded(depth) {
            return;
        }
        let words = &command.texts;
        let Some(target) = words.get(1) else {
            return;
        };
        if self.resolve_analyser_hook(&words[0], &words[1..]) != Some(AnalyserHookId::OoDefine) {
            return;
        }
        let expanded = |at: usize| {
            command
                .expand_word
                .as_ref()
                .and_then(|expand| expand.get(at))
                .copied()
                .unwrap_or(false)
        };
        if words.len() > 3 {
            let config =
                tcl_lexer::SourceSegmentationPurpose::NestedScript.config(self.file_lexer_config());
            for (start, body) in command.argv[3..]
                .iter()
                .filter(|token| token.kind == TokenType::Str && !token.in_quote)
                .filter_map(|token| self.token_interior(token))
            {
                for nested in tcl_source::segment::segment_commands_with_offset_and_config(
                    body, start, config,
                ) {
                    self.read_definition_call(&nested, depth + 1, unread);
                }
            }
        }
        // Nor does the walk record what such a body defines on a named class.
        let known = depth == 0 && !expanded(1) && !is_dynamic_word(target);
        let added = if (1..words.len()).any(expanded) {
            Added::Unknown
        } else if words.len() == 3 {
            let braced = command
                .argv
                .get(2)
                .is_some_and(|token| token.kind == TokenType::Str);
            // The class record holds a written body of a known class.
            if (known && braced) || (!braced && !is_dynamic_word(&words[2])) {
                Added::Nothing
            } else {
                Added::Unknown
            }
        } else {
            self.members_added_inline(&words[0], &words[2..], known)
        };
        match (added, known) {
            (Added::Nothing, _) | (Added::Names(_), true) => {}
            (Added::Names(names), false) => unread.names.extend(names),
            (Added::Unknown, false) => unread.any_class = true,
            (Added::Unknown, true) => {
                unread.classes.extend(self.canonicalise_class_name(target));
            }
        }
    }

    /// The members that `oo::define C <words>` adds. A `known` class records
    /// its relations itself.
    fn members_added_inline(&self, definer: &str, words: &[String], known: bool) -> Added {
        let Some(grammar) = self.definition_grammar(definer) else {
            return Added::Nothing;
        };
        let context = self.analysis_context();
        let dialect = context.context().authoring_query();
        let mut side = TclOoDefinitionSide::Class;
        for (at, keyword) in words.iter().enumerate() {
            if is_dynamic_word(keyword) {
                return Added::Unknown;
            }
            let Some(member) = grammar.definition_member(keyword, side, Some(dialect)) else {
                return Added::Nothing;
            };
            if member.kind == MemberKind::Wrapper {
                side = side.wrapped_by(member);
                continue;
            }
            let arguments = &words[at + 1..];
            if member.all_args_ref.is_some() || member.retraction.is_some() {
                return if known && !arguments.iter().any(|word| is_dynamic_word(word)) {
                    Added::Nothing
                } else {
                    Added::Unknown
                };
            }
            let names: Vec<String> = member
                .indices_for_call_in(arguments, Some(dialect), tcl_registry::ArgRole::Name)
                .filter_map(|index| arguments.get(index).cloned())
                .collect();
            return if names.iter().any(|name| is_dynamic_word(name)) {
                Added::Unknown
            } else {
                Added::Names(names)
            };
        }
        Added::Nothing
    }
}
