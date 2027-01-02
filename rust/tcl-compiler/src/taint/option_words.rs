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
//! Which words no switch can reach: `regexp $re $text` reads no `-…` in
//! `$text` where each call of the procedure gives it an expression that starts
//! with something else, since a command stops to look for switches there.

use std::collections::HashSet;

use tcl_lexer::{LexerConfig, TokenType};
use tcl_registry::CommandRegistry;
use tcl_registry::prelude::Traits;

use super::{TaintWarning, arg_index_span, dialect_to_point, embedded, option_scan_region};
use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::interprocedural::resolve_call_target;
use crate::ir::Statement;
use crate::ir_helpers::{CommandWord, evaluated_command_substitutions, statement_command_words};
use crate::ssa::{SsaStatement, Symbol, Version};
use crate::value_shapes::parse_command_substitution_with_config;

const MAX_COPIES: usize = 8;

/// The calls of the procedures of a file.
pub(super) struct OptionWords<'a> {
    pub(super) cu: &'a CompilationUnit,
    pub(super) registry: &'a CommandRegistry,
    /// The parameters of the procedure to ask about.
    pub(super) params: &'a [String],
}

impl OptionWords<'_> {
    /// Whether the word of `fu` that `warning` is about surely comes after one
    /// that ends the switches.
    pub(super) fn is_out_of_reach(&self, fu: &FunctionUnit, warning: &TaintWarning) -> bool {
        if !self.cu.ir_module.traced_variables.is_empty() {
            return false;
        }
        let statements = fu.ssa.blocks.values().flat_map(|block| &block.statements);
        let mut found = statements
            .filter_map(|stmt| self.is_after_plain_word(fu, stmt, warning))
            .peekable();
        found.peek().is_some() && found.all(|is_after| is_after)
    }

    /// `None` for a statement without that word.
    fn is_after_plain_word(
        &self,
        fu: &FunctionUnit,
        stmt: &SsaStatement,
        warning: &TaintWarning,
    ) -> Option<bool> {
        let dialect = self.registry.profile();
        let config = LexerConfig::for_profile(dialect);
        let statement = &stmt.statement;
        let (command, mut args, tokens) = match statement {
            Statement::Call { args, tokens, .. } | Statement::Barrier { args, tokens, .. } => {
                let command = statement.canonical_command_or_source().to_owned();
                (command, args.clone(), tokens.as_ref())
            }
            Statement::AssignValue { value, .. } => {
                let (command, args) = parse_command_substitution_with_config(value, config)?;
                (command, args, None)
            }
            _ => return None,
        };
        let word = (0..args.len())
            .find(|&index| arg_index_span(statement, index, config) == Some(warning.span))?;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let point = dialect_to_point(dialect);
        let profile = self
            .registry
            .resolve_option_terminator(&command, &words, point)?;
        for arg in &mut args[profile.scan_start.min(word)..word] {
            if self.is_plain_parameter(fu, stmt, arg) {
                "plain".clone_into(arg);
            }
        }
        let is_braced = |index: usize| {
            let kind = tokens.and_then(|tokens| tokens.argv_kinds.get(index + 1));
            kind == Some(&TokenType::Str)
        };
        let region = option_scan_region(
            &args,
            profile.scan_start,
            profile.options,
            profile.reserved_trailing_words,
            is_braced,
        );
        Some(!region.contains(&word))
    }

    /// Whether `word` is a parameter as the caller gave it, and each call gives
    /// it a word that starts with no `-`.
    fn is_plain_parameter(&self, fu: &FunctionUnit, stmt: &SsaStatement, word: &str) -> bool {
        let Some(name) = embedded::whole_variable(word) else {
            return false;
        };
        let Some(position) = self.params.iter().position(|param| *param == name) else {
            return false;
        };
        let is_entry = fu.ssa.var_symbol(&name).is_some_and(|var| {
            stmt.uses.get(&var) == Some(&0) && !fu.ssa.nested.shares_a_place(&fu.ssa, var)
        });
        is_entry && self.calls_give_plain_words(&fu.name, position)
    }

    fn calls_give_plain_words(&self, callee: &str, position: usize) -> bool {
        let known = HashSet::from([callee.to_owned()]);
        let mut calls = HashSet::new();
        for (_, fu) in self.cu.analysable_body_units_with_identity() {
            for stmt in fu.ssa.blocks.values().flat_map(|block| &block.statements) {
                let nested = evaluated_command_substitutions(&stmt.statement, self.registry);
                let own = statement_command_words(&stmt.statement);
                for words in own.into_iter().chain(nested.all_commands().cloned()) {
                    let Some((head, args)) = words.split_first() else {
                        continue;
                    };
                    if resolve_call_target(&head.text, &[], &fu.name, &known).is_none() {
                        continue;
                    }
                    let is_plain = args.iter().take(position + 1).all(|word| !word.expanded)
                        && args
                            .get(position)
                            .and_then(|word| self.first_char(fu, stmt, word, 0))
                            .is_some_and(|first| first != '-');
                    if !is_plain {
                        return false;
                    }
                    let texts: Vec<String> = args.iter().map(|word| word.raw.clone()).collect();
                    calls.insert((fu.abs_span(stmt.statement.span()).start(), texts));
                }
            }
        }
        // One more stands in the definition. Any other may be a call as well.
        let name = callee.rsplit("::").next().unwrap_or(callee);
        !calls.is_empty() && mentions(&self.cu.source, name) == calls.len() + 1
    }

    /// The character that the value of `word` starts with, where it is known.
    fn first_char(
        &self,
        fu: &FunctionUnit,
        stmt: &SsaStatement,
        word: &CommandWord,
        depth: usize,
    ) -> Option<char> {
        if word.braced_literal || (!word.substituted && !word.expanded) {
            return first_of(&word.text, !word.braced_literal);
        }
        if let Some(name) = embedded::whole_variable(&word.text) {
            let var = fu.ssa.var_symbol(&name)?;
            return self.first_of_version(fu, var, *stmt.uses.get(&var)?, depth);
        }
        first_of(&word.text, true)
    }

    fn first_of_version(
        &self,
        fu: &FunctionUnit,
        var: Symbol,
        version: Version,
        depth: usize,
    ) -> Option<char> {
        if depth > MAX_COPIES || fu.ssa.nested.shares_a_place(&fu.ssa, var) {
            return None;
        }
        let mut statements = fu.ssa.blocks.values().flat_map(|block| &block.statements);
        let stmt = statements.find(|stmt| stmt.defs.get(&var) == Some(&version))?;
        let (name, value) = match &stmt.statement {
            Statement::AssignConst { name, value, .. } => {
                return (*name == fu.ssa.var_name(var))
                    .then(|| first_of(value, false))
                    .flatten();
            }
            Statement::AssignValue { name, value, .. } => (name, value),
            _ => return None,
        };
        if name != fu.ssa.var_name(var) {
            return None;
        }
        let config = LexerConfig::for_profile(self.registry.profile());
        let text = match parse_command_substitution_with_config(value, config) {
            // `subst` changes no character that starts no substitution.
            Some((command, args)) => {
                let spec = self.registry.get(&command)?;
                let own = |name: &String| name.rsplit("::").next() == Some(&command);
                let substitutes = spec.traits.contains(Traits::PERFORMS_SUBSTITUTION)
                    && !self.cu.procedures.keys().any(own);
                args.last().filter(|_| substitutes)?.clone()
            }
            None => value.clone(),
        };
        let Some(copied) = embedded::whole_variable(&text) else {
            return first_of(&text, true);
        };
        let copied = fu.ssa.var_symbol(&copied)?;
        let first = self.first_of_version(fu, copied, *stmt.uses.get(&copied)?, depth + 1)?;
        first_of(first.encode_utf8(&mut [0; 4]), true)
    }
}

/// The first character of `text`, unless Tcl may read another there.
fn first_of(text: &str, is_source: bool) -> Option<char> {
    let first = text.chars().next()?;
    let is_read = is_source && matches!(first, '$' | '[' | '\\' | '"' | '{');
    (!is_read).then_some(first)
}

/// How often `name` stands in `source` as a word of its own.
fn mentions(source: &str, name: &str) -> usize {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    source
        .match_indices(name)
        .filter(|(at, _)| {
            !source[..*at].ends_with(is_part) && !source[at + name.len()..].starts_with(is_part)
        })
        .count()
}
