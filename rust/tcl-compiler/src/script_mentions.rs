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

//! Which variables a script the CFG does not lower may read.
//!
//! A quoted body, a body or template inside `[…]`, and the body of an
//! `apply` that reaches its caller all run while a statement does, yet no
//! statement of the function stands for their commands, so the word scan of
//! [`crate::ssa::uses_of_classified`] sees at most the `$name`s they spell.
//! This module answers for the rest: every word of such a script that could
//! name a variable *mentions* it. A mention is a may-read. SSA records it as
//! [`crate::ssa::UseClass::Quoted`], which keeps the store feeding it and
//! claims no read a diagnostic could report.
//!
//! Which words are scripts is the registry's answer, by role and trait. A word
//! is matched by its text and by what its backslashes make of it, since a
//! quoted script is substituted once before it runs and again as it runs.

use std::collections::{BTreeSet, HashSet};

use tcl_lexer::LexerConfig;
use tcl_registry::frame_effect::{FrameArgLayout, FrameLevel};
use tcl_registry::{ArgRole, BodyKind, CommandRegistry, Traits};

use crate::cfg::Terminator;
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::ir::Statement;
use crate::ir_helpers::{
    CommandWord, EvaluatedCommandSubstitutions, evaluated_command_substitutions,
    expression_command_substitutions_with_replay, nested_bodies, text_command_substitutions,
};
use crate::segmenter::SegmentedCommand;

/// How many times a word's backslashes are read: once as the quoted word is
/// substituted, once as the script runs, once more for a script in it.
const ESCAPE_ROUNDS: usize = 3;

/// The variables the scripts of one statement or terminator may read.
#[derive(Debug, Default)]
pub(crate) struct ScriptMentions {
    /// Each run of name characters of the scripts' words.
    runs: HashSet<String>,
    /// The words themselves, searched for a name no such run can spell.
    texts: Vec<String>,
    /// A script is computed at run time, so it may read any variable.
    any: bool,
}

impl ScriptMentions {
    /// The mentions of the scripts `stmt` runs that the CFG does not lower.
    pub(crate) fn of_statement(stmt: &Statement, registry: &CommandRegistry) -> Self {
        let mut found = Self::default();
        if stmt.is_executable_invocation() {
            found.add_statement(stmt, &Reader::of(registry), 0);
        }
        found
    }

    /// The mentions of the scripts an iRules `after` in `stmt` leaves to a
    /// timer: they run later, in the connection's scope.
    pub(crate) fn of_statement_timers(stmt: &Statement, registry: &CommandRegistry) -> Self {
        let mut found = Self::default();
        if stmt.is_executable_invocation() {
            found.add_statement(stmt, &Reader::of_timers(registry), 0);
        }
        found
    }

    /// [`Self::of_statement_timers`] for a block's terminator.
    pub(crate) fn of_terminator_timers(
        terminator: Option<&Terminator>,
        registry: &CommandRegistry,
    ) -> Self {
        Self::read_terminator(terminator, &Reader::of_timers(registry))
    }

    /// The mentions of the scripts a block's terminator runs.
    pub(crate) fn of_terminator(
        terminator: Option<&Terminator>,
        registry: &CommandRegistry,
    ) -> Self {
        Self::read_terminator(terminator, &Reader::of(registry))
    }

    fn read_terminator(terminator: Option<&Terminator>, reader: &Reader<'_>) -> Self {
        let mut found = Self::default();
        let registry = reader.registry;
        match terminator {
            Some(Terminator::Branch { condition, .. }) => found.add_substitutions(
                &expression_command_substitutions_with_replay(condition, registry, None, None),
                reader,
            ),
            Some(Terminator::Return {
                value,
                expr,
                braced,
                ..
            }) => {
                if let Some(value) = value.as_deref().filter(|_| !braced) {
                    found.add_substitutions(&text_command_substitutions(value, registry), reader);
                }
                if let Some(expr) = expr {
                    found.add_substitutions(
                        &expression_command_substitutions_with_replay(expr, registry, None, None),
                        reader,
                    );
                }
            }
            _ => {}
        }
        found
    }

    /// Whether no script was found.
    pub(crate) fn is_empty(&self) -> bool {
        !self.any && self.texts.is_empty()
    }

    /// Whether a script may read `name`, an array by its base name.
    pub(crate) fn mentions(&self, name: &str) -> bool {
        if self.is_empty() {
            return false;
        }
        let base = crate::naming::normalise_var_name(name);
        self.any
            || if base.bytes().all(is_name_byte) {
                self.runs.contains(base.trim_start_matches(':'))
            } else {
                self.texts.iter().any(|text| text.contains(base))
            }
    }

    /// Those of `names` the scripts mention.
    pub(crate) fn among<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
        if self.is_empty() {
            return BTreeSet::new();
        }
        names
            .into_iter()
            .filter(|name| self.mentions(name))
            .map(str::to_owned)
            .collect()
    }

    fn add_statement(&mut self, stmt: &Statement, reader: &Reader<'_>, depth: u32) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            self.any = true;
            return;
        }
        if let Statement::Call {
            command,
            canonical_command,
            args,
            tokens,
            ..
        }
        | Statement::Barrier {
            command,
            canonical_command,
            args,
            tokens,
            ..
        } = stmt
        {
            let words: Vec<Word<'_>> = args
                .iter()
                .enumerate()
                .map(|(index, text)| Word {
                    text,
                    braced: tokens
                        .as_ref()
                        .is_some_and(|tokens| tokens.arg_is_braced_literal(index)),
                })
                .collect();
            self.add_command(
                canonical_command.as_deref().unwrap_or(command),
                &words,
                reader,
                depth,
            );
        }
        self.add_substitutions(
            &evaluated_command_substitutions(stmt, reader.registry),
            reader,
        );
        // Only an opaque `switch` reaches a block with bodies of its own.
        for body in nested_bodies(stmt) {
            for stmt in &body.statements {
                self.add_statement(stmt, reader, depth + 1);
            }
        }
    }

    fn add_substitutions(&mut self, found: &EvaluatedCommandSubstitutions, reader: &Reader<'_>) {
        for command in found.all_commands() {
            let Some((head, args)) = command.split_first() else {
                continue;
            };
            let words: Vec<Word<'_>> = args.iter().map(Word::from).collect();
            self.add_command(&head.text, &words, reader, 0);
        }
    }

    /// Add the scripts among the words of one command that runs here.
    fn add_command(&mut self, head: &str, words: &[Word<'_>], reader: &Reader<'_>, depth: u32) {
        if reader.timers {
            self.add_timers(head, words, reader, depth);
            return;
        }
        for Evaluated { index, script } in reader.scripts(head, words) {
            let word = words[index];
            if script && word.braced {
                self.add_script(word.text, reader, depth);
            } else {
                self.any |= script && substitutes(word.text);
                self.add_text(word.text, reader);
            }
        }
    }

    /// Add the scripts one command leaves to a timer, itself or in a script it
    /// runs.
    fn add_timers(&mut self, head: &str, words: &[Word<'_>], reader: &Reader<'_>, depth: u32) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            self.any = true;
            return;
        }
        let now = Reader::of(reader.registry);
        for word in reader.deferred(head, words) {
            if word.braced {
                self.add_script(word.text, &now, depth);
            } else {
                self.any |= substitutes(word.text);
                self.add_text(word.text, &now);
            }
        }
        let scripts = reader.scripts(head, words);
        for script in scripts.iter().filter(|found| found.script) {
            let word = words[script.index];
            if word.braced {
                for command in reader.commands(word.text) {
                    self.add_timers(command.name(), &Word::of(&command), reader, depth + 1);
                }
            }
        }
    }

    /// Add a script whose text is known: every word of its commands, save a
    /// head and a name the command only writes.
    fn add_script(&mut self, script: &str, reader: &Reader<'_>, depth: u32) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            self.any = true;
            return;
        }
        for command in reader.commands(script) {
            let words = Word::of(&command);
            let head = command.name();
            let scripts = reader.scripts(head, &words);
            let written = reader.only_written(head, &words);
            self.add_text(head, reader);
            for (index, word) in words.iter().enumerate() {
                if word.braced
                    && scripts
                        .iter()
                        .any(|found| found.script && found.index == index)
                {
                    self.add_script(word.text, reader, depth + 1);
                } else if !written.contains(&index) {
                    self.add_text(word.text, reader);
                }
            }
        }
    }

    /// Add one word, as written and as its backslashes are read.
    fn add_text(&mut self, text: &str, reader: &Reader<'_>) {
        let mut text = text.to_owned();
        for _ in 0..ESCAPE_ROUNDS {
            self.runs.extend(
                text.split(|c: char| c.is_ascii() && !is_name_byte(c as u8))
                    .map(|run| run.trim_start_matches(':'))
                    .filter(|run| !run.is_empty())
                    .map(str::to_owned),
            );
            let read = reader.config.read_escapes(&text).map_or_else(
                || tcl_lexer::backslash_subst(&text).into_owned(),
                std::borrow::Cow::into_owned,
            );
            let last = read == text;
            self.texts.push(std::mem::replace(&mut text, read));
            if last {
                break;
            }
        }
    }
}

/// Whether `byte` can be part of a bare variable name; every byte of a
/// non-ASCII character can in some release.
const fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':') || !byte.is_ascii()
}

/// Whether an unbraced word substitutes a variable or a command.
fn substitutes(text: &str) -> bool {
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' => {
                bytes.next();
            }
            b'$' | b'[' => return true,
            _ => {}
        }
    }
    false
}

/// One argument word of a command.
#[derive(Clone, Copy)]
struct Word<'a> {
    text: &'a str,
    braced: bool,
}

impl<'a> Word<'a> {
    /// The argument words of a segmented command.
    fn of(command: &'a SegmentedCommand) -> Vec<Self> {
        (1..command.texts.len())
            .map(|index| Self {
                text: &command.texts[index],
                braced: command.argv[index].kind == tcl_lexer::TokenType::Str
                    && command.single_token_word[index],
            })
            .collect()
    }
}

impl<'a> From<&'a CommandWord> for Word<'a> {
    fn from(word: &'a CommandWord) -> Self {
        Self {
            text: &word.text,
            braced: word.braced_literal,
        }
    }
}

/// A word a command evaluates.
struct Evaluated {
    index: usize,
    /// It is a script, whose commands can be told apart.
    script: bool,
}

impl Evaluated {
    const fn script(index: usize) -> Self {
        Self {
            index,
            script: true,
        }
    }

    const fn text(index: usize) -> Self {
        Self {
            index,
            script: false,
        }
    }
}

/// The registry's answers about a command's words.
struct Reader<'a> {
    registry: &'a CommandRegistry,
    config: LexerConfig,
    /// Only the scripts left to a timer count.
    timers: bool,
}

impl<'a> Reader<'a> {
    fn of(registry: &'a CommandRegistry) -> Self {
        Self {
            registry,
            config: LexerConfig::for_profile(registry.profile()),
            timers: false,
        }
    }

    fn of_timers(registry: &'a CommandRegistry) -> Self {
        Self {
            timers: true,
            ..Self::of(registry)
        }
    }

    fn commands(&self, script: &str) -> Vec<SegmentedCommand> {
        crate::segmenter::segment_commands_with_offset_and_config(script, 0, self.config)
    }

    /// The scripts `head` leaves to a timer.
    fn deferred<'w>(&self, head: &str, words: &[Word<'w>]) -> Vec<Word<'w>> {
        let args: Vec<&str> = words.iter().map(|word| word.text).collect();
        if !self
            .registry
            .get(head)
            .is_some_and(|spec| spec.traits.contains(Traits::DEFERS_BODY))
        {
            return Vec::new();
        }
        self.registry
            .arg_indices_for_role(head, &args, ArgRole::Body)
            .into_iter()
            .filter_map(|index| words.get(index).copied())
            .collect()
    }

    /// The words of `head` it evaluates as a script or a template where it can
    /// reach the variables of this frame, and the expressions a quoted word
    /// spells; the operands of a braced one are the word scan's.
    fn scripts(&self, head: &str, words: &[Word<'_>]) -> Vec<Evaluated> {
        let args: Vec<&str> = words.iter().map(|word| word.text).collect();
        let Some(spec) = self.registry.get(head) else {
            return Vec::new();
        };
        let of_role = |role| {
            let mut indices = self.registry.arg_indices_for_role(head, &args, role);
            indices.retain(|&index| index < words.len());
            indices
        };
        let all = |from: usize| (from..words.len()).map(Evaluated::script);
        if let Some(effect) = spec.frame_effect {
            match effect.layout {
                FrameArgLayout::ScriptInCurrentFrame => return all(0).collect(),
                FrameArgLayout::ScriptInSelectedFrame => {
                    let skipped = effect.level_word_len(&args);
                    let elsewhere = skipped == 0
                        || matches!(
                            FrameLevel::parse_in(args[0], self.registry),
                            Some(FrameLevel::Relative(up)) if up > 0
                        );
                    return if elsewhere {
                        Vec::new()
                    } else {
                        all(skipped).collect()
                    };
                }
                FrameArgLayout::AliasPairs | FrameArgLayout::OpaqueCallerVars => {}
            }
        }
        if spec.traits.contains(Traits::PERFORMS_SUBSTITUTION) {
            return (0..words.len()).map(Evaluated::text).collect();
        }
        let mut scripts: Vec<Evaluated> = Vec::new();
        let kind = args
            .first()
            .and_then(|word| spec.resolve_subcommand(word))
            .map_or(spec.body_kind, |sub| sub.body_kind);
        if kind != BodyKind::Structural {
            let bodies = of_role(ArgRole::Body);
            // The arms of a case list the source does not spell out.
            if bodies.is_empty() && spec.case_list.is_some() {
                scripts.extend(words.len().checked_sub(1).map(Evaluated::script));
            }
            scripts.extend(bodies.into_iter().map(Evaluated::script));
        }
        scripts.extend(
            of_role(ArgRole::Expr)
                .into_iter()
                .filter(|&index| !words[index].braced)
                .map(Evaluated::text),
        );
        let lambdas = of_role(ArgRole::LambdaLiteral);
        if lambdas
            .iter()
            .any(|&index| self.reaches_caller(words[index].text))
        {
            // The caller's variable may be named by an argument.
            scripts.extend((0..words.len()).map(Evaluated::text));
        }
        scripts.extend(
            of_role(ArgRole::CommandPrefix)
                .into_iter()
                .filter(|&index| self.reaches_caller(words[index].text))
                .map(Evaluated::text),
        );
        scripts
    }

    /// Whether the text of a lambda or a callback names a command that
    /// reaches another frame.
    fn reaches_caller(&self, text: &str) -> bool {
        text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | ':')))
            .any(|word| self.registry.frame_effect(word).is_some())
    }

    /// The words that name a variable `head` only writes: it neither reads the
    /// value nor needs the variable to exist.
    fn only_written(&self, head: &str, words: &[Word<'_>]) -> Vec<usize> {
        let args: Vec<&str> = words.iter().map(|word| word.text).collect();
        if self
            .registry
            .invocation_traits(head, &args, None)
            .intersects(Traits::READS_BEFORE_WRITE | Traits::DESTROYS_VARIABLE)
        {
            return Vec::new();
        }
        let read = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::VarRead);
        self.registry
            .arg_indices_for_role(head, &args, ArgRole::VarWrite)
            .into_iter()
            .filter(|index| !read.contains(index))
            .filter(|&index| {
                words
                    .get(index)
                    .is_some_and(|word| word.braced || !substitutes(word.text))
            })
            .collect()
    }
}
