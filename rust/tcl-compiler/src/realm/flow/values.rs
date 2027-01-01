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
//! The values that variables may hold, for a command whose name is computed:
//! `rename $name old_$name`.

use rustc_hash::FxHashMap;
use tcl_registry::{ArgRole, ClausePlan};
use tcl_syntax::list::split_list_in;

use super::super::Reading;
use super::{Scan, Walk, literal_word};
use crate::alias::command_table_transitions;
use crate::segmenter::SegmentedCommand;

/// How many spellings of one statement are followed.
const MAX_SPELLINGS: usize = 64;

/// The values the text shows for the variables of one frame, each since it was
/// first written there.
#[derive(Clone, Default)]
pub(super) struct Values(FxHashMap<String, Vec<String>>);

impl Values {
    fn add(&mut self, name: &str, value: String) {
        let known = self.0.entry(name.to_owned()).or_default();
        if known.len() < MAX_SPELLINGS && !known.contains(&value) {
            known.push(value);
        }
    }
}

/// A word split at the variables in it.
enum Part<'s> {
    Text(&'s str),
    Variable(&'s str),
}

impl Scan<'_> {
    /// Keep what `seg` gives a variable.
    pub(super) fn note_value(&mut self, seg: &SegmentedCommand, resolved: &str) {
        if !self.reads_values() || seg.texts.len() != 3 {
            return;
        }
        let assigns = self
            .registry
            .get(resolved)
            .is_some_and(|spec| spec.assigns_variable_at == Some(0) && spec.subcommands.is_empty());
        if let (true, Some(name)) = (assigns, literal_word(seg, 1)) {
            for value in self.values_of(seg, 2) {
                self.values.add(name, value);
            }
        }
    }

    /// Keep what the lists of a loop give its variables.
    pub(super) fn note_loop(&mut self, seg: &SegmentedCommand, plan: &ClausePlan) {
        if !self.reads_values() {
            return;
        }
        for clause in &plan.clauses {
            let (Some(names), Some(list)) = (
                clause.operand(ArgRole::LoopVarList),
                clause.operand(ArgRole::Value),
            ) else {
                continue;
            };
            let Some(Ok(names)) =
                literal_word(seg, names + 1).map(|list| split_list_in(list, self.config.escapes))
            else {
                continue;
            };
            for list in self.values_of(seg, list + 1) {
                let items = split_list_in(&list, self.config.escapes).unwrap_or_default();
                for (item, name) in items.iter().zip(names.iter().cycle()) {
                    self.values.add(name, item.to_string());
                }
            }
        }
    }

    /// Keep the parameters of the procedure `seg` defines as `body`.
    pub(super) fn note_parameters(&mut self, seg: &SegmentedCommand, body: u32) {
        if let Some(Ok(parameters)) = literal_word(seg, 2)
            .filter(|_| self.reads_values())
            .map(|list| split_list_in(list, self.config.escapes))
        {
            let parameters = parameters.iter().map(ToString::to_string).collect();
            self.parameters.insert(body, parameters);
        }
    }

    /// What the call `seg` gives the parameters of `body`.
    pub(super) fn arguments(&self, seg: &SegmentedCommand, body: u32) -> Values {
        let mut values = Values::default();
        let Some(parameters) = self.parameters.get(&body) else {
            return values;
        };
        for (at, parameter) in parameters.iter().enumerate() {
            let parts = split_list_in(parameter, self.config.escapes).unwrap_or_default();
            let Some(name) = parts.first() else { continue };
            if at + 1 < seg.texts.len() {
                for value in self.values_of(seg, at + 1) {
                    values.add(name, value);
                }
            } else if let Some(default) = parts.get(1) {
                values.add(name, default.to_string());
            }
        }
        values
    }

    /// Follow `seg`, which names a command that it rebinds by a variable, once
    /// for each name the variable may hold here.
    pub(super) fn computed_names(
        &mut self,
        seg: &SegmentedCommand,
        namespace: &str,
        valid: bool,
        walk: Walk<'_>,
    ) {
        if !self.reads_values() || self.values.0.is_empty() {
            return;
        }
        let words: Vec<usize> = (1..seg.texts.len()).collect();
        for (pass, args) in self.spellings(seg, &words).into_iter().enumerate() {
            let transitions = command_table_transitions(self.registry, &seg.texts[0], &args);
            self.may_run(seg, |scan| {
                for transition in transitions.command_bindings() {
                    scan.rebind(namespace, transition, valid, seg.argv[0].span.start());
                    if valid {
                        let walk = Walk {
                            placed: walk.placed && pass == 0,
                            ..walk
                        };
                        scan.track_procedure(seg, namespace, transition, walk);
                    }
                }
            });
        }
    }

    fn reads_values(&self) -> bool {
        self.follows && self.map.reading == Reading::Rewrites
    }

    /// The values that `word` may have, none where the text does not show them.
    fn values_of(&self, seg: &SegmentedCommand, word: usize) -> Vec<String> {
        if let Some(text) = literal_word(seg, word) {
            return vec![text.to_owned()];
        }
        let spellings = self.spellings(seg, &[word]);
        spellings.into_iter().flatten().collect()
    }

    /// `words` with each variable in them replaced by what it may hold, each
    /// variable by the same value in all of them. A word with anything else to
    /// substitute stays as it is; none where no word changes.
    fn spellings(&self, seg: &SegmentedCommand, words: &[usize]) -> Vec<Vec<String>> {
        let parts: Vec<Option<Vec<Part<'_>>>> =
            words.iter().map(|&word| self.parts(seg, word)).collect();
        let mut names: Vec<&str> = Vec::new();
        for part in parts.iter().flatten().flatten() {
            if let Part::Variable(name) = part
                && !names.contains(name)
            {
                names.push(name);
            }
        }
        if names.is_empty() {
            return Vec::new();
        }
        let choices: Vec<&[String]> = names.iter().map(|name| &self.values.0[*name][..]).collect();
        let count = choices.iter().map(|values| values.len()).product::<usize>();
        (0..count.min(MAX_SPELLINGS))
            .map(|mut pick| {
                let mut chosen: FxHashMap<&str, &str> = FxHashMap::default();
                for (name, values) in names.iter().zip(&choices) {
                    chosen.insert(name, &values[pick % values.len()]);
                    pick /= values.len();
                }
                let spell = |part: &Part<'_>| match part {
                    Part::Text(text) => (*text).to_owned(),
                    Part::Variable(name) => chosen[name].to_owned(),
                };
                words
                    .iter()
                    .zip(&parts)
                    .map(|(&word, parts)| match parts {
                        Some(parts) => parts.iter().map(spell).collect(),
                        None => seg.texts[word].clone(),
                    })
                    .collect()
            })
            .collect()
    }

    /// The parts of a word that only substitutes variables with known values.
    fn parts<'s>(&self, seg: &'s SegmentedCommand, word: usize) -> Option<Vec<Part<'s>>> {
        let text = seg.texts[word].as_str();
        if seg.argv[word].kind == tcl_lexer::TokenType::Str
            || !text.contains('$')
            || text.contains(['[', '\\'])
        {
            return None;
        }
        let mut parts = Vec::new();
        let mut from = 0;
        while let Some(dollar) = text[from..].find('$').map(|at| from + at) {
            let extent = tcl_lexer::var_ref_extent(text.as_bytes(), dollar, self.config)?;
            let name = extent.variable_in(text);
            if !extent.is_complete() || !self.values.0.contains_key(name) {
                return None;
            }
            parts.push(Part::Text(&text[from..dollar]));
            parts.push(Part::Variable(name));
            from = extent.end;
        }
        parts.push(Part::Text(&text[from..]));
        Some(parts)
    }
}
