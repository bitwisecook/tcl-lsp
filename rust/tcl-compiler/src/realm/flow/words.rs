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
//! What the words of a command may be, where the text shows the values of the
//! variables in them.

use std::rc::Rc;

use rustc_hash::FxHashMap;
use tcl_lexer::TokenType;
use tcl_lexer::word_parts::{SubstFlags, WordPart, decompose_spanned_raw_indices};
use tcl_registry::value_transfer::{EvalRoute, NativeEvalId, resolve_semantics};
use tcl_syntax::list::{join_list, list_element, split_list_in};

use super::values::{Known, MAX_BUILT, MAX_SPELLINGS};
use super::{Scan, Values, literal_word};
use crate::segmenter::SegmentedCommand;

/// How deep the substitutions of a word are read into one another.
const MAX_NESTING: u8 = 8;

/// One way to read some words of a command.
pub(super) struct Spelling {
    pub(super) words: Vec<String>,
    /// Which of them still hold something that isn't known, as it is written.
    pub(super) open: Vec<bool>,
}

impl Spelling {
    /// The words as the text of one command.
    fn command(
        &self,
        expands: impl Fn(usize) -> bool,
        escapes: tcl_dialect::EscapeSyntax,
    ) -> String {
        let words = self.words.iter().zip(&self.open).enumerate();
        let text: Vec<String> = words
            .map(|(at, (word, &open))| match split_list_in(word, escapes) {
                Ok(items) if expands(at) && !open => join_list(items.iter().map(AsRef::as_ref)),
                _ if open => word.clone(),
                _ => list_element(word),
            })
            .collect();
        text.join(" ")
    }
}

/// A piece of a word.
pub(super) enum Part {
    Text(String),
    /// A variable whose values are known.
    Variable(String),
    /// What something else in the word may give.
    Value(Known),
    /// A substitution whose result follows from its words.
    Command(Command),
    /// What isn't known, as it is written.
    Open(String),
}

/// A command in a substitution.
pub(super) struct Command {
    words: Vec<Vec<Part>>,
    /// It gives a list of its words.
    lists: bool,
    written: String,
}

/// One value for each variable and each [`Part::Value`] in some words.
struct Choice<'c> {
    variables: FxHashMap<&'c str, &'c str>,
    values: std::vec::IntoIter<&'c str>,
}

/// The variables and the other values in `words`, in the order they stand.
fn choices_in<'p>(words: &[&'p [Part]], names: &mut Vec<&'p str>, values: &mut Vec<&'p Known>) {
    for part in words.iter().copied().flatten() {
        match part {
            Part::Variable(name) if !names.contains(&&**name) => names.push(name),
            Part::Value(known) => values.push(known),
            Part::Command(command) => {
                let words: Vec<&[Part]> = command.words.iter().map(Vec::as_slice).collect();
                choices_in(&words, names, values);
            }
            Part::Variable(_) | Part::Text(_) | Part::Open(_) => {}
        }
    }
}

const fn is_plain(part: &Part) -> bool {
    matches!(part, Part::Text(_) | Part::Variable(_))
}

impl Scan<'_> {
    pub(super) fn reads_values(&self) -> bool {
        self.follows && self.values != Values::Nothing
    }

    /// The values that `word` may have, where the text shows them.
    pub(super) fn values_of(&mut self, seg: &SegmentedCommand, word: usize) -> Option<Known> {
        if let Some(text) = literal_word(seg, word) {
            return Some(Known::one(text));
        }
        let parts = self.parts(seg, word, 0);
        if let [Part::Variable(name)] = &parts[..] {
            return self.variables.get(name);
        }
        self.values_from(&parts)
    }

    /// What `parts` give together. One that isn't all known counts where it
    /// may be a script that changes a binding.
    fn values_from(&mut self, parts: &[Part]) -> Option<Known> {
        let spellings = self.combine(&[parts]);
        let mut known = Known {
            more: spellings.more,
            ..Known::default()
        };
        for spelling in spellings.all {
            if !spelling.open[0] || self.acts(&spelling.words[0]) {
                known.add(&Rc::from(&*spelling.words[0]));
            }
        }
        (!known.values.is_empty()).then_some(known)
    }

    /// The ways to read `words` with each variable in them replaced by what it
    /// may hold, by the same value in all of them. A word with anything that
    /// isn't known stays as it is.
    pub(super) fn spellings(&mut self, seg: &SegmentedCommand, words: &[usize]) -> Spellings {
        let parts: Vec<Vec<Part>> = words
            .iter()
            .map(|&word| {
                let parts = self.parts(seg, word, 0);
                if parts.iter().any(|part| matches!(part, Part::Open(_))) {
                    return vec![Part::Open(seg.texts[word].clone())];
                }
                parts
            })
            .collect();
        let parts: Vec<&[Part]> = parts.iter().map(Vec::as_slice).collect();
        self.combine(&parts)
    }

    /// The scripts that `words` of `seg` may be together, where they may change
    /// a binding. What isn't known stays as it is written.
    pub(super) fn computed_scripts(
        &mut self,
        seg: &SegmentedCommand,
        words: std::ops::Range<usize>,
    ) -> Vec<String> {
        if !self.reads_values() {
            return Vec::new();
        }
        let parts: Vec<Vec<Part>> = words.map(|word| self.parts(seg, word, 0)).collect();
        let parts: Vec<&[Part]> = parts.iter().map(Vec::as_slice).collect();
        let mut scripts: Vec<String> = Vec::new();
        for spelling in self.combine(&parts).all {
            let script = spelling.words.join(" ");
            if !scripts.contains(&script) && self.acts(&script) {
                scripts.push(script);
            }
        }
        scripts
    }

    /// The commands that `seg` may be, where its head is computed or a word of
    /// it gives several.
    pub(super) fn computed_commands(&mut self, seg: &SegmentedCommand) -> Vec<String> {
        let expands = |word: usize| {
            let words = seg.expand_word.as_ref();
            words.is_some_and(|words| words.get(word) == Some(&true))
        };
        let several = seg
            .expand_word
            .as_ref()
            .is_some_and(|it| it.contains(&true));
        if !self.reads_values() || (!several && literal_word(seg, 0).is_some()) {
            return Vec::new();
        }
        let parts: Vec<Vec<Part>> = (0..seg.texts.len())
            .map(|word| self.parts(seg, word, 0))
            .collect();
        let parts: Vec<&[Part]> = parts.iter().map(Vec::as_slice).collect();
        let mut commands: Vec<String> = Vec::new();
        for spelling in self.combine(&parts).all {
            let mut open = spelling.open.iter().enumerate();
            // No procedure with an empty name is followed.
            let unnamed = spelling.words[0].is_empty() && !expands(0);
            if unnamed || open.any(|(word, open)| *open && (word == 0 || expands(word))) {
                continue;
            }
            let command = spelling.command(expands, self.config.escapes);
            if !commands.contains(&command) && self.acts(&command) {
                commands.push(command);
            }
        }
        commands
    }

    /// The text before the first and after the last variable of `word`.
    pub(super) fn around_variables(
        &mut self,
        seg: &SegmentedCommand,
        word: usize,
    ) -> Option<(String, String)> {
        let parts = self.parts(seg, word, 0);
        let varies = parts.iter().any(|part| matches!(part, Part::Variable(_)));
        if !varies || !parts.iter().all(is_plain) {
            return None;
        }
        let text = |part: Option<&Part>| match part {
            Some(Part::Text(text)) => text.trim_start_matches(':').to_owned(),
            _ => String::new(),
        };
        Some((text(parts.first()), text(parts.last())))
    }

    /// Each way to choose the values in `words`.
    fn combine(&self, words: &[&[Part]]) -> Spellings {
        let (mut names, mut values) = (Vec::new(), Vec::new());
        let plain: Vec<&[Part]> = words
            .iter()
            .copied()
            .filter(|parts| parts.iter().all(is_plain))
            .collect();
        choices_in(&plain, &mut names, &mut values);
        let first = names.len();
        choices_in(words, &mut names, &mut values);
        let known: Vec<Known> = names
            .iter()
            .map(|name| self.variables.get(name).unwrap_or_default())
            .collect();
        let choices: Vec<&Known> = known.iter().chain(values).collect();
        let count = |known: &[&Known]| {
            let sizes = known.iter().map(|known| known.values.len());
            sizes.fold(1, usize::saturating_mul)
        };
        let all = (0..count(&choices).min(MAX_SPELLINGS))
            .map(|mut pick| {
                let mut chosen = Vec::with_capacity(choices.len());
                for known in &choices {
                    chosen.push(&*known.values[pick % known.values.len()]);
                    pick /= known.values.len();
                }
                let values = chosen.split_off(names.len());
                let mut choice = Choice {
                    variables: names.iter().copied().zip(chosen).collect(),
                    values: values.into_iter(),
                };
                let words = words.iter().map(|parts| self.spell(parts, &mut choice));
                let (words, open) = words.unzip();
                Spelling { words, open }
            })
            .collect();
        // What only a substitution multiplies is open, as it is without it.
        let plain = &choices[..first];
        Spellings {
            all,
            more: count(plain) > MAX_SPELLINGS || plain.iter().any(|known| known.more),
            varies: !choices.is_empty(),
        }
    }

    /// The word that `parts` make, and whether some of it isn't known.
    fn spell(&self, parts: &[Part], choice: &mut Choice<'_>) -> (String, bool) {
        let mut word = String::new();
        let mut open = false;
        for part in parts {
            match part {
                Part::Text(text) => word.push_str(text),
                Part::Variable(name) => word.push_str(choice.variables[&**name]),
                Part::Value(_) => word.push_str(choice.values.next().unwrap_or_default()),
                Part::Command(command) => {
                    let result = self.result(command, choice);
                    let (text, partly) = result.unwrap_or_else(|| (command.written.clone(), true));
                    open |= partly;
                    word.push_str(&text);
                }
                Part::Open(text) => {
                    open = true;
                    word.push_str(text);
                }
            }
        }
        (word, open)
    }

    /// What `command` gives, and whether some of it isn't known.
    fn result(&self, command: &Command, choice: &mut Choice<'_>) -> Option<(String, bool)> {
        let words = command.words.iter().map(|parts| self.spell(parts, choice));
        let (words, open): (Vec<String>, Vec<bool>) = words.unzip();
        let open = open.contains(&true);
        if command.lists {
            return Some((join_list(words[1..].iter().map(String::as_str)), open));
        }
        let text = join_list(words.iter().map(String::as_str));
        (!open && text.len() <= MAX_BUILT)
            .then(|| self.fold(&text))
            .flatten()
            .map(|text| (text, false))
    }

    fn parts(&mut self, seg: &SegmentedCommand, word: usize, depth: u8) -> Vec<Part> {
        if let Some(text) = literal_word(seg, word) {
            return vec![Part::Text(text.to_owned())];
        }
        let text = &seg.texts[word];
        if seg.argv[word].kind == TokenType::Str {
            return vec![Part::Open(text.clone())];
        }
        self.parts_of(text, depth)
    }

    fn parts_of(&mut self, text: &str, depth: u8) -> Vec<Part> {
        let flags = SubstFlags::default();
        // The index of an element is read by itself.
        let pieces = decompose_spanned_raw_indices(text.as_bytes(), flags, self.config);
        let mut parts = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let known = match piece.part {
                WordPart::Text(run) => String::from_utf8(run.into_owned()).ok().map(Part::Text),
                WordPart::Variable(reference) => {
                    let name = String::from_utf8_lossy(reference.name).into_owned();
                    match reference.index.as_deref() {
                        None => self.variables.get(&name).map(|_| Part::Variable(name)),
                        Some([WordPart::Text(index)]) => {
                            let index = String::from_utf8_lossy(index).into_owned();
                            self.element(&name, &index, depth)
                        }
                        Some(_) => None,
                    }
                }
                WordPart::Command(script) => std::str::from_utf8(script)
                    .ok()
                    .and_then(|script| self.command(script, depth)),
                WordPart::ParseError(_) => None,
            };
            let written = || {
                text.get(piece.start..piece.end)
                    .unwrap_or_default()
                    .to_owned()
            };
            parts.push(known.unwrap_or_else(|| Part::Open(written())));
        }
        parts
    }

    /// The values of the element of `array` that `index` gives.
    fn element(&mut self, array: &str, index: &str, depth: u8) -> Option<Part> {
        if !index.contains(['$', '[', '\\']) {
            let name = format!("{array}({index})");
            return self.variables.get(&name).map(|_| Part::Variable(name));
        }
        if depth >= MAX_NESTING {
            return None;
        }
        let parts = self.parts_of(index, depth + 1);
        let keys = self.combine(&[&parts]);
        let mut known = Known {
            more: keys.more,
            ..Known::default()
        };
        for key in keys.all.iter().filter(|key| !key.open[0]) {
            if let Some(more) = self.variables.get(&format!("{array}({})", key.words[0])) {
                known.join(&more);
            }
        }
        (!known.values.is_empty()).then_some(Part::Value(known))
    }

    /// The command `script` of a substitution, where what it gives may follow
    /// from its words.
    fn command(&mut self, script: &str, depth: u8) -> Option<Part> {
        let head = script.split_whitespace().next()?;
        let spec = self.registry.get(head.trim_start_matches(':'))?;
        let assigns = spec.assigns_variable_at == Some(0) && spec.subcommands.is_empty();
        if depth >= MAX_NESTING
            || !assigns && !crate::const_subst::head_may_fold(self.registry, script)
        {
            return None;
        }
        let commands = self.commands(script, 0);
        let [seg] = &commands[..] else { return None };
        if assigns {
            // Such as `set name`, which reads it.
            let name = literal_word(seg, 1).filter(|_| seg.texts.len() == 2)?;
            let known = self.variables.get(name);
            return known.map(|_| Part::Variable(name.to_owned()));
        }
        if seg
            .expand_word
            .as_ref()
            .is_some_and(|it| it.contains(&true))
        {
            return None;
        }
        let lists = resolve_semantics(spec, None, None).route()
            == Some(EvalRoute::Direct {
                id: NativeEvalId::ListOfArgs,
            });
        let words = (0..seg.texts.len()).map(|word| self.parts(seg, word, depth + 1));
        Some(Part::Command(Command {
            words: words.collect(),
            lists,
            written: format!("[{script}]"),
        }))
    }

    fn fold(&self, command: &str) -> Option<String> {
        if let Some(known) = self.folded.borrow().get(command) {
            return known.clone();
        }
        let value = crate::const_subst::ConstSubstCtx {
            registry: self.registry,
            resolution_namespace: "::",
            version: self.registry.runtime_version(),
            defining_class: None,
            trusts: &|_| true,
            lookup_var: &|_| None,
            availability: None,
            source_encoding: None,
        }
        .fold_cmd_subst(command);
        let mut folded = self.folded.borrow_mut();
        folded.insert(command.to_owned(), value.clone());
        value
    }
}

/// The ways to read some words of a command.
pub(super) struct Spellings {
    pub(super) all: Vec<Spelling>,
    /// There are more than are kept.
    pub(super) more: bool,
    /// Something in the words was replaced by what it may be.
    pub(super) varies: bool,
}
