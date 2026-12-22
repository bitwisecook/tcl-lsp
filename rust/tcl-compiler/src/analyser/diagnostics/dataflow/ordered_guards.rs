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

//! Whether the guard of a conditionally run script rests on a variable the
//! script reads.
//!
//! `test t1 {} -constraints hasx -body {puts $x}` skips its body unless
//! `testConstraint hasx [info exists x]` found `x`, so a read of `x` there is
//! not proven unset however absent `x` is (#3144). The registrations are read
//! from the document's text, through the variables and procedures their values
//! name. A guard that says nothing about the variable leaves the read alone.

use std::cell::OnceCell;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::Span;
use tcl_registry::symbol_def::DefinedSymbolKind;
use tcl_registry::value_transfer::{DomainFact, Existence, FactView};
use tcl_registry::{CommandRegistry, Traits};

use crate::analyser::Analyser;
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::realm::HeadVerdict;
use crate::segmenter::segment_commands_with_offset_and_config;
use crate::tcl_expr_eval::{
    ConditionReading, FoldPolicy, PlaceFact, condition_edge_facts, constant_condition,
};

/// A command that gives its first argument a meaning: `set n …`, `proc p …`,
/// `testConstraint c …`.
struct Definer {
    start: u32,
    nested: bool,
    /// The command, and the words of each enclosing command that decide
    /// whether it runs.
    text: Vec<Span>,
    /// The value word, where the command registers a constraint.
    constraint: Option<Span>,
}

/// What a satisfied constraint says of a variable.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Says {
    Nothing,
    MayBeSet,
    Unset,
}

/// The guards of one document's scripts, indexed on first use.
pub(super) struct Guards<'a> {
    analyser: &'a Analyser,
    registry: &'a CommandRegistry,
    definers: OnceCell<FxHashMap<String, Vec<Definer>>>,
}

impl<'a> Guards<'a> {
    pub(super) fn new(analyser: &'a Analyser, registry: &'a CommandRegistry) -> Self {
        Self {
            analyser,
            registry,
            definers: OnceCell::new(),
        }
    }

    /// Whether the script `guard` admits may find `name` set because of what
    /// the guard tests, though nothing shows `name` set before it.
    pub(super) fn may_rest_on(&self, guard: Span, name: &str) -> bool {
        let text = unbraced(self.slice(guard));
        let name = plain(name);
        let at = guard.start();
        let negated = text
            .strip_prefix('!')
            .filter(|name| is_constraint_name(name));
        if let Some(constraint) = negated {
            return self.constraint(constraint, false, name, at) == Says::MayBeSet;
        }
        if text.split_whitespace().all(is_constraint_name) {
            let says: Vec<_> = text
                .split_whitespace()
                .map(|constraint| self.constraint(constraint, true, name, at))
                .collect();
            return !says.contains(&Says::Unset) && says.contains(&Says::MayBeSet);
        }
        self.proves_unset(text, true, name, at) != Some(true) && self.mentions(vec![text], name, at)
    }

    fn slice(&self, span: Span) -> &'a str {
        self.analyser
            .source
            .get(span.as_range())
            .unwrap_or_default()
            .trim_end()
    }

    /// What `constraint` holding (or, not `holds`, failing) says of `name`,
    /// from the registrations that may be in force at `at`.
    fn constraint(&self, constraint: &str, holds: bool, name: &str, at: u32) -> Says {
        let mut registrations: Vec<_> = self
            .definers()
            .iter()
            .filter(|(word, _)| *word == constraint || word.contains(['$', '[']))
            .flat_map(|(_, definers)| definers)
            .filter(|definer| definer.start < at)
            .filter_map(|definer| Some((definer, self.slice(definer.constraint?))))
            .collect();
        registrations.sort_unstable_by_key(|(definer, _)| definer.start);
        if let Some(last) = registrations
            .iter()
            .rposition(|(definer, _)| !definer.nested)
        {
            registrations.drain(..last);
        }
        let policy = FoldPolicy::from_registry(self.registry);
        let says: Vec<_> = registrations
            .iter()
            .map(|&(definer, value)| {
                let expr = crate::parse_expr_for_profile(unbraced(value), self.registry.profile());
                match constant_condition(&expr, policy) {
                    // A constraint that never holds admits no script.
                    Some(value) if !definer.nested => {
                        return if value == holds || registrations.len() > 1 {
                            Says::Nothing
                        } else {
                            Says::MayBeSet
                        };
                    }
                    _ => {}
                }
                if self.proves_unset(value, holds, name, at) == Some(true) {
                    return Says::Unset;
                }
                let text = definer.text.iter().map(|&span| self.slice(span)).collect();
                if self.mentions(text, name, at) {
                    Says::MayBeSet
                } else {
                    Says::Nothing
                }
            })
            .collect();
        if says.contains(&Says::MayBeSet) {
            Says::MayBeSet
        } else if !says.is_empty() && says.iter().all(|says| *says == Says::Unset) {
            Says::Unset
        } else {
            Says::Nothing
        }
    }

    /// Whether `value`, a command or an `expr` of a condition, being `holds`
    /// proves `name` unset. `None` where it says nothing of `name`.
    fn proves_unset(&self, value: &str, holds: bool, name: &str, at: u32) -> Option<bool> {
        let config = self.analyser.lexer_config();
        let mut text = unbraced(value).to_owned();
        if let Some(script) = value
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
            && let [command] = segment_commands_with_offset_and_config(script, 0, config).as_slice()
            && let [head, body] = command.texts.as_slice()
            && self
                .registry
                .get(head)
                .is_some_and(|spec| spec.traits.contains(Traits::EXPR_CONCATENATES_ARGS))
        {
            text.clone_from(body);
        }
        let expr = crate::parse_expr_for_profile(&text, self.registry.profile());
        let trusted = |head: &str| {
            matches!(
                self.analyser.head_identities.verdict_at(head, at),
                HeadVerdict::Builtin(_)
            )
        };
        let edges = condition_edge_facts(
            &expr,
            ConditionReading {
                registry: self.registry,
                config,
                policy: FoldPolicy::from_registry(self.registry),
                trusted: &trusted,
            },
        );
        let edge = if holds { edges.on_true } else { edges.on_false };
        edge.iter().find_map(|fact| match fact {
            PlaceFact {
                place,
                fact: FactView::Domain(DomainFact::Existence(fact)),
                ..
            } if plain(place) == name => Some(*fact == Existence::Unbound),
            _ => None,
        })
    }

    /// Whether `texts`, or the definition before `at` of a word they use,
    /// spells `name`.
    fn mentions(&self, texts: Vec<&'a str>, name: &str, at: u32) -> bool {
        let mut seen = FxHashSet::default();
        let mut pending = texts;
        while let Some(text) = pending.pop() {
            for word in words(text) {
                if word == name || word.rsplit("::").next() == Some(name) {
                    return true;
                }
                if !seen.insert(word) {
                    continue;
                }
                for definer in self.definers().get(word).into_iter().flatten() {
                    if definer.start < at {
                        pending.extend(definer.text.iter().map(|&span| self.slice(span)));
                    }
                }
            }
        }
        false
    }

    fn definers(&self) -> &FxHashMap<String, Vec<Definer>> {
        self.definers.get_or_init(|| {
            let mut definers = FxHashMap::default();
            let end = u32::try_from(self.analyser.source.len()).unwrap_or(0);
            self.index(Span::new(0, end), &[], 0, &mut definers);
            definers
        })
    }

    fn index(
        &self,
        script: Span,
        enclosing: &[Span],
        depth: u32,
        definers: &mut FxHashMap<String, Vec<Definer>>,
    ) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let Some(text) = self.analyser.source.get(script.as_range()) else {
            return;
        };
        let config = self.analyser.lexer_config();
        for command in segment_commands_with_offset_and_config(text, script.start(), config) {
            let end = command.span.end().min(script.end());
            let words: Vec<Span> = (0..command.argv.len())
                .map(|index| {
                    let start = command.argv[index].span.start();
                    let next = command.argv.get(index + 1);
                    Span::new(
                        start,
                        next.map_or(end, |token| token.span.start()).max(start),
                    )
                })
                .collect();
            let [head, args @ ..] = words.as_slice() else {
                continue;
            };
            let spec = match self
                .analyser
                .head_identities
                .verdict_at(self.slice(*head), head.start())
            {
                HeadVerdict::Builtin(target) => self.registry.get(&target),
                _ => None,
            };
            if spec.is_some_and(|spec| spec.ordered_caller_scripts.is_some()) {
                continue;
            }
            if let Some(&first) = args.first() {
                let symbol = spec
                    .and_then(|spec| spec.defines_symbol)
                    .filter(|symbol| symbol.kind == DefinedSymbolKind::Constraint);
                let mut text = vec![Span::new(head.start(), end)];
                text.extend(enclosing);
                definers
                    .entry(plain(unbraced(self.slice(first))).to_owned())
                    .or_default()
                    .push(Definer {
                        start: head.start(),
                        nested: depth > 0,
                        text,
                        constraint: symbol
                            .and_then(|symbol| args.get(usize::from(symbol.requires_arg?)))
                            .copied(),
                    });
            }
            for (index, &word) in words.iter().enumerate() {
                let spelled = self.slice(word);
                if !spelled.starts_with('{') || !spelled.ends_with('}') || spelled.len() < 2 {
                    continue;
                }
                let start = word.start() + 1;
                let length = u32::try_from(spelled.len() - 2).unwrap_or(0);
                let mut around = enclosing.to_vec();
                around.extend(words[..index].iter().chain(&words[index + 1..]));
                self.index(
                    Span::new(start, start + length),
                    &around,
                    depth + 1,
                    definers,
                );
            }
        }
    }
}

/// The text a word quotes, whether or not its span takes in the closer.
fn unbraced(text: &str) -> &str {
    let (inner, closer) = match text.as_bytes().first() {
        Some(b'{') => (&text[1..], '}'),
        Some(b'"') => (&text[1..], '"'),
        _ => return text.trim(),
    };
    inner.strip_suffix(closer).unwrap_or(inner).trim()
}

/// `name` without its element index and global marker.
fn plain(name: &str) -> &str {
    let name = crate::naming::split_element_ref(name).map_or(name, |(array, _)| array);
    name.strip_prefix("::").unwrap_or(name)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | ':' | '.')))
        .map(|word| word.trim_matches(':'))
        .filter(|word| !word.is_empty())
}

fn is_constraint_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '.'))
}
