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

//! Which commands register a constraint, and which calls may run them.

use super::conditions::is_constraint_name;
use super::{Guards, Registration, Role, Uses, identities};
use rustc_hash::FxHashSet;
use std::rc::Rc;
use tcl_lexer::Span;
use tcl_registry::{ArgRole, Traits};
use tcl_source::segment::SegmentedCommand;
use tcl_syntax::naming::{is_dynamic_word, qualify};
use tcl_syntax::word_rules::WordValueRules;

impl<'a> Guards<'a> {
    /// Whether `at` is in a procedure, which runs after what the document says
    /// anywhere.
    pub(super) fn is_deferred(&self, at: u32) -> bool {
        let mut deferred = self.cache.deferred.borrow_mut();
        *deferred.entry(at).or_insert_with(|| {
            self.index().definers.iter().any(|definer| {
                definer.role == Role::Procedure
                    && definer.command.as_range().contains(&(at as usize))
            })
        })
    }

    /// The registrations of `constraint` that may be in force at `at`, or,
    /// `deferred`, at any time.
    pub(super) fn registrations(
        &self,
        constraint: &str,
        at: u32,
        deferred: bool,
    ) -> Vec<Registration<'a>> {
        let index = self.index();
        let computed = index
            .dynamic
            .iter()
            .filter_map(|(word, id)| Some((*id, self.spells(word, *id, constraint)?)));
        let named = index.constraints.get(constraint).into_iter().flatten();
        let mut unsure = FxHashSet::default();
        let direct: Vec<_> = named.map(|&id| (id, true)).chain(computed).collect();
        let direct = direct.into_iter().filter_map(|(id, sure)| {
            if !sure {
                unsure.insert(id);
            }
            let Role::Constraint(Some(value)) = index.definers[id].role else {
                return None;
            };
            Some((id, Some(self.slice(value))))
        });
        // A procedure given the name may be the one that registers it.
        let through = index
            .by_variable
            .get(&qualify("::", constraint))
            .into_iter()
            .flatten()
            .filter(|&&id| {
                let caller = index.definers[id].caller.as_ref();
                caller.is_some_and(|call| index.registers(call))
            })
            .map(|&id| (id, None));
        let mut found: Vec<_> = direct
            .chain(through)
            .filter(|&(id, value)| {
                let command = index.definers[id].command;
                let ran = if value.is_some() {
                    command.end() <= at
                } else {
                    command.start() < at
                };
                deferred || ran
            })
            .collect();
        found.sort_unstable_by_key(|&(id, _)| index.definers[id].order);
        if deferred && let Some(procedure) = self.procedure_at(at) {
            // One the procedure is certain to make before replaces the rest.
            let here = |id: usize| index.procedure_of(index.definers[id].scope) == Some(procedure);
            let last = found.iter().rfind(|&&(id, value)| {
                let definer = &index.definers[id];
                let made = definer.is_sure_there() && definer.command.end() <= at;
                here(id) && made && value.is_some() && !unsure.contains(&id)
            });
            if let Some(&(last, _)) = last {
                let replaced = index.definers[last].command.end();
                found.retain(|&(id, _)| {
                    let scope = index.definers[id].scope;
                    if here(id) {
                        index.reaches_there(id, Some(last), at)
                    } else {
                        index.is_deferred(scope) && self.may_be_called(scope, replaced, at)
                    }
                });
            }
        }
        if !deferred {
            self.drop_replaced(&mut found, &unsure, at);
        }
        found
    }

    /// Whether `scope` is in a procedure, method or lambda the document may run
    /// from `from` to `to`: anything but a procedure whose name it does not
    /// call there. Another procedure may call it at any time, as may whatever
    /// is given its name.
    pub(super) fn may_be_called(&self, scope: Option<usize>, from: u32, to: u32) -> bool {
        let index = self.index();
        let repeats = |place: u32| {
            index.scopes.iter().any(|scope| {
                let command = scope.command.as_range();
                command.contains(&(place as usize)) && command.contains(&(to as usize))
            })
        };
        std::iter::successors(scope, |&scope| index.scopes[scope].parent).all(|scope| {
            let calls = self.calls(index.scopes[scope].command);
            calls.as_ref().as_ref().is_none_or(|calls| {
                calls.iter().any(|&place| {
                    self.is_deferred(place)
                        || !self.starts_command(place)
                        || (place >= from && (place < to || repeats(place)))
                })
            })
        })
    }

    /// Whether the name at `place` is plainly a command's first word.
    fn starts_command(&self, place: u32) -> bool {
        let before = &self.analyser.source[..place as usize];
        let before = before.trim_end_matches(|c: char| c.is_alphanumeric() || "_:".contains(c));
        let before = before.trim_end_matches([' ', '\t']);
        before.is_empty() || before.ends_with(['\n', ';', '['])
    }

    /// Where the document spells the name of the procedure `command` defines,
    /// outside it. `None` of any other command, or one Tcl runs unasked.
    pub(super) fn calls(&self, command: Span) -> Rc<Option<Vec<u32>>> {
        let mut called = self.cache.called.borrow_mut();
        let calls = called
            .entry(command.start())
            .or_insert_with(|| Rc::new(self.spelled_calls(command)));
        Rc::clone(calls)
    }

    fn spelled_calls(&self, command: Span) -> Option<Vec<u32>> {
        let index = self.index();
        let (name, _) = index.procedure_tails.iter().find(|(_, ids)| {
            ids.iter()
                .any(|&id| index.definers[id].command.start() == command.start())
        })?;
        // One of a built-in's name, or `unknown`.
        if self.registry.get(name).is_some() {
            return None;
        }
        let inside = command.as_range();
        let part = |byte: Option<&u8>| {
            byte.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        };
        let source = &self.analyser.source;
        let bytes = source.as_bytes();
        let spelled = source.match_indices(name.as_str()).filter(|&(at, _)| {
            !inside.contains(&at)
                && !part(at.checked_sub(1).and_then(|before| bytes.get(before)))
                && !part(bytes.get(at + name.len()))
        });
        Some(
            spelled
                .filter_map(|(at, _)| u32::try_from(at).ok())
                .collect(),
        )
    }

    /// Whether the computed name `word` of registration `id` is certain to be
    /// `constraint`. `None` if it cannot be.
    pub(super) fn spells(&self, word: &str, id: usize, constraint: &str) -> Option<bool> {
        let index = self.index();
        let definer = &index.definers[id];
        let literal = word.find(['$', '[', '\\']).unwrap_or(word.len());
        let (prefix, computed) = word.split_at(literal);
        let rest = constraint.strip_prefix(prefix)?;
        if let Some(value) = self.folded(computed, definer.start()) {
            return (value == rest).then_some(true);
        }
        let forms = self.references(computed);
        let [(form, literal)] = forms.as_slice() else {
            return Some(false);
        };
        let bare = computed
            .trim_start_matches(['$', '{'])
            .trim_end_matches('}');
        if bare != form || index.is_deferred(definer.scope) {
            return Some(false);
        }
        let (own, fallback) = identities(form, *literal, &definer.namespace);
        let mut values = FxHashSet::default();
        for name in std::iter::once(own).chain(fallback) {
            for id in self.writers_before(&name, definer.outer) {
                if !self.is_literal(id) {
                    return Some(false);
                }
                values.extend(self.words_of(id).into_iter().map(|(word, _)| word));
            }
        }
        (values.is_empty() || values.contains(rest)).then_some(values.len() == 1)
    }

    /// What the bracketed command `text`, at `at`, gives, if its words settle that.
    fn folded(&self, text: &str, at: u32) -> Option<String> {
        let command = self.bracketed_command(text)?;
        let words: Vec<_> = (0..command.texts.len())
            .map(|index| self.name_word(&command, index))
            .collect();
        let args: Option<Vec<&str>> = words
            .iter()
            .skip(1)
            .map(|(word, literal)| literal.then_some(&**word))
            .collect();
        let version = self.registry.profile()?.const_fold_version();
        self.builtin(&command.texts[0], at)?
            .run_const_fold(&args?, version)
    }

    /// The arguments of `definer` other than its scripts and what it writes,
    /// and the command itself.
    pub(super) fn operands(&self, id: usize) -> Option<(SegmentedCommand, Vec<usize>)> {
        let definer = &self.index().definers[id];
        let command = self
            .commands(self.slice(definer.command), 0)
            .into_iter()
            .next()?;
        let head = command.texts.first()?;
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let mut others = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Body);
        if definer.caller.is_none() {
            others.extend(self.written(head, &args));
        }
        let operands = (0..args.len())
            .filter(|index| !others.contains(index))
            .collect();
        Some((command, operands))
    }

    /// The words of the lists `definer` spells, each with whether it is
    /// literal.
    fn words_of(&self, id: usize) -> Vec<(String, bool)> {
        let rules = WordValueRules::of_profile(self.registry.profile());
        let Some((command, operands)) = self.operands(id) else {
            return Vec::new();
        };
        operands
            .into_iter()
            .flat_map(|index| {
                let (list, literal) = self.name_word(&command, index + 1);
                let words = rules.split_list_tolerant(&list).into_iter();
                words
                    .map(|word| (word.trim_matches(['[', ']', '"']).to_owned(), literal))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Whether what `definer` writes is in the words it spells.
    fn is_literal(&self, id: usize) -> bool {
        let Some((command, operands)) = self.operands(id) else {
            return false;
        };
        let head = &command.texts[0];
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let copies = self
            .builtin(head, self.index().definers[id].start())
            .is_some_and(|spec| {
                spec.assigns_variable_at.is_some()
                    && !spec.traits.contains(Traits::READS_BEFORE_WRITE)
            });
        let loops = !self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::LoopVarList)
            .is_empty();
        (copies || loops)
            && operands
                .iter()
                .all(|&index| self.name_word(&command, index + 1).1)
    }

    /// The variables whose names the variable `holder` may hold at `at`.
    pub(super) fn named_in(&self, holder: &str, at: u32) -> Uses {
        let index = self.index();
        let mut uses = Uses::default();
        for id in self.writers_before(holder, at) {
            let definer = &index.definers[id];
            for (word, literal) in self.words_of(id) {
                if !literal && is_dynamic_word(&word) {
                    self.named_by(&word, &definer.namespace, &mut uses);
                } else if literal || is_constraint_name(&word) {
                    let name = (&*word, literal);
                    self.use_variable(name, &definer.namespace, definer.start(), &mut uses);
                }
            }
        }
        uses
    }

    /// The constraint expressions `variable` may hold at `at`: a whole value
    /// where a command spells it, or else each constraint it names.
    pub(super) fn constraints_in(&self, variable: &str, at: u32) -> Vec<String> {
        let index = self.index();
        let mut found = Vec::new();
        for id in self.writers_before(variable, at) {
            let whole = (!index.definers[id].loops && self.is_literal(id))
                .then(|| self.operands(id))
                .flatten();
            if let Some((command, operands)) = whole
                && let [value] = operands.as_slice()
            {
                found.push(self.name_word(&command, *value + 1).0.into_owned());
            } else {
                let words = self.words_of(id).into_iter().map(|(word, _)| word);
                found.extend(words.filter(|word| index.constraints.contains_key(word)));
            }
        }
        found
    }
}
