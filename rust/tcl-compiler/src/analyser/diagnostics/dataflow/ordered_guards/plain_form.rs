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

//! The document without the commands that run a caught script in the global
//! frame.
//!
//! `uplevel #0 {…}` and `namespace eval` in code of the document's own level run
//! their script in the frame they stand in. Where a `catch` or `try` stops an
//! error of it, what it leaves depends on what handles that error, which the
//! plain analysis follows once the script stands in the place of its command.

use std::collections::{BTreeMap, BTreeSet};

use super::caught_hosts::{Answer, Host};
use super::root_script::{Spelling, spelling_of};
use super::{
    ArgRole, FxHashSet, Guards, Index, Role, Span, Traits, command_args, is_braced, mentions,
    word_spans,
};

/// The document's text, as long as before, with each such script in the place of
/// its command, and the globals that it answers for.
pub(in super::super) struct PlainForm {
    pub source: String,
    pub names: Vec<String>,
    hosts: Vec<Host>,
    answers: Vec<Answer>,
    /// Those that each such write may leave as they are (`regexp`).
    pub matched: Vec<String>,
    /// Those that are certainly unset after the last such write, with where.
    unset: Vec<(String, u32)>,
}

impl PlainForm {
    /// Texts with each command around a `catch` that does not matter to a read
    /// reduced to that, and which of `reads` each is for.
    pub fn bare_texts(&self, reads: &[(String, Span)]) -> Vec<(String, Vec<usize>)> {
        let mut texts: Vec<(BTreeMap<usize, bool>, Vec<usize>)> = Vec::new();
        for (nth, (name, read)) in reads.iter().enumerate() {
            let name = tail_of(name);
            let wanted: BTreeMap<usize, bool> = (self.hosts.iter().enumerate())
                .filter(|(_, host)| host.writes.contains(name))
                .map(|(id, host)| (id, host.is_idle_at(read.start())))
                .collect();
            if !wanted.values().any(|&idle| idle) {
                continue;
            }
            let fits = |(known, _): &&mut (BTreeMap<usize, bool>, Vec<usize>)| {
                (wanted.iter()).all(|(id, idle)| known.get(id).is_none_or(|known| known == idle))
            };
            if let Some((known, of)) = texts.iter_mut().find(fits) {
                known.extend(wanted);
                of.push(nth);
            } else {
                texts.push((wanted, vec![nth]));
            }
        }
        let reduced = |hosts: BTreeMap<usize, bool>| {
            let mut bare = self.source.clone().into_bytes();
            for (id, _) in hosts.into_iter().filter(|&(_, idle)| idle) {
                self.hosts[id].reduce(&mut bare);
            }
            String::from_utf8(bare).ok()
        };
        (texts.into_iter())
            .filter_map(|(hosts, of)| Some((reduced(hosts)?, of)))
            .collect()
    }

    /// The text where every such script succeeds, if a command looks at whether
    /// one does. The scripts are as `document` has them, if given.
    pub fn succeeding(&self, document: Option<&str>) -> Option<String> {
        let mut text = self.source.clone().into_bytes();
        let mut done: Option<Span> = None;
        for answer in &self.answers {
            if done.is_none_or(|done| done.end() <= answer.before.start()) {
                answer.succeed(&mut text, document.unwrap_or(&self.source));
                done = Some(answer.before);
            }
        }
        String::from_utf8(text).ok().filter(|_| done.is_some())
    }

    /// Whether something may have unset `name` after its last write.
    pub fn is_unset(&self, name: &str, read: u32) -> bool {
        (self.unset.iter()).any(|(unset, from)| unset == name && *from < read)
            || (self.hosts.iter())
                .any(|host| host.is_idle_at(read) && host.unset.iter().any(|unset| unset == name))
    }
}

pub(super) fn holds(outer: Span, inner: Span) -> bool {
    outer.as_range().contains(&(inner.start() as usize)) && inner.end() <= outer.end()
}

/// The name of the variable that `name` or its element belongs to.
pub(in super::super) fn tail_of(name: &str) -> &str {
    let name = name.trim_start_matches(':');
    name.split('(').next().unwrap_or(name)
}

impl Index {
    /// The writers and destroyers of `name` in any namespace.
    pub(super) fn writers_of_tail(&self, name: &str) -> impl Iterator<Item = usize> {
        let spelled = (self.by_variable.iter()).filter(move |(variable, _)| {
            let parts = variable.rsplit_once("::");
            parts.is_some_and(|(_, tail)| tail == name)
        });
        spelled.flat_map(|(_, ids)| ids).copied()
    }
}

impl Guards<'_> {
    pub(in super::super) fn plain_form(&self) -> Option<PlainForm> {
        let index = self.index();
        let caught = |id: usize| self.is_in_caught(id);
        // `uplevel` in a namespace's script leaves the namespace, too.
        let shifted = |id: usize| {
            let scope = index.definers[id].scope;
            scope.is_some_and(|scope| index.scopes[scope].shifted)
        };
        let mut names: FxHashSet<&str> = index
            .by_variable
            .iter()
            .filter_map(|(name, writers)| {
                let (space, tail) = name.rsplit_once("::")?;
                let mut writers = writers.iter().filter(|&&id| caught(id));
                let global = writers.any(|&id| space.is_empty() || shifted(id));
                (global && !tail.contains(['(', '$', '['])).then_some(tail)
            })
            .collect();
        let mut source = self.analyser.source.clone().into_bytes();
        let mut in_place = Vec::new();
        let mut left: Vec<Span> = Vec::new();
        for &command in &index.elsewhere {
            if names.is_empty() {
                return None;
            }
            if left.iter().any(|&outer| holds(outer, command)) {
                continue;
            }
            let judged = (index.caught.iter()).any(|&(caught, _)| holds(command, caught));
            let placed = self.script_in_place(command);
            // The names it hides: all it mentions, or those of its namespace.
            let own = match placed {
                Some((_, true)) => String::new(),
                Some((script, false)) => self.without_other_frames(script),
                None => self.slice(command).to_owned(),
            };
            let shows = |name: &str| {
                let global = || matches!(spelling_of(&own, name), Spelling::Global);
                !mentions(&own, name) || (placed.is_some() && global())
            };
            if judged {
                names.retain(|name| shows(name));
            } else if placed.is_none() || !names.iter().all(|name| shows(name)) {
                left.push(command);
                continue;
            }
            if let Some((script, _)) = placed {
                in_place.push(script);
                blank_around(&mut source, command, script);
            }
        }
        if names.is_empty() {
            return None;
        }
        for script in in_place {
            for name in &names {
                spell_bare(&mut source[script.as_range()], name);
            }
        }
        let source = String::from_utf8(source).ok()?;
        let catchers: BTreeSet<usize> = index.caught.iter().map(|&(_, id)| id).collect();
        let answers = (catchers.iter())
            .filter_map(|&catcher| self.answer(catcher))
            .collect();
        let hosts = (catchers.into_iter())
            .filter_map(|catcher| self.idle_host(catcher, &names, &source))
            .collect();
        let unset = (names.iter())
            .filter_map(|name| Some(((*name).to_owned(), self.unset_after_caught(name)?)))
            .collect();
        let matched = (names.iter())
            .filter(|name| self.may_not_match(name))
            .map(|&name| name.to_owned())
            .collect();
        Some(PlainForm {
            hosts,
            answers,
            matched,
            unset,
            names: names.into_iter().map(str::to_owned).collect(),
            source,
        })
    }

    /// Whether the definer stands in a caught script of another frame.
    fn is_in_caught(&self, id: usize) -> bool {
        let index = self.index();
        let writer = &index.definers[id];
        writer.role != Role::Procedure
            && !index.is_deferred(writer.scope)
            && index
                .caught
                .iter()
                .any(|&(caught, _)| holds(caught, writer.command))
    }

    /// Whether each caught write of the global `name` depends on what its
    /// command finds.
    fn may_not_match(&self, name: &str) -> bool {
        let index = self.index();
        let mut writers = (index.writers_of_tail(name))
            .filter(|&id| self.is_in_caught(id) && index.definers[id].role != Role::Destroyer)
            .peekable();
        writers.peek().is_some()
            && writers.all(|id| {
                let definer = &index.definers[id];
                let certain = self.only_command(definer.command).is_none_or(|command| {
                    let args = command_args(&command);
                    let traits = self.registry.call_traits(&command.texts[0], &args);
                    traits.contains(Traits::READS_BEFORE_WRITE)
                });
                !definer.overwrites && definer.caller.is_none() && !certain
            })
    }

    /// Where a command after the last caught write of the global `name` unsets
    /// it, in the same script or for certain.
    fn unset_after_caught(&self, name: &str) -> Option<u32> {
        let index = self.index();
        let (unsets, writes): (Vec<_>, Vec<_>) = (index.writers_of_tail(name))
            .partition(|&id| index.definers[id].role == Role::Destroyer);
        let caught = writes.into_iter().filter(|&id| self.is_in_caught(id));
        let last = caught.map(|id| index.definers[id].start()).max()?;
        unsets
            .into_iter()
            .filter(|&id| index.definers[id].is_sure() || self.is_in_caught(id))
            .map(|id| index.definers[id].start())
            .filter(|&unset| unset > last)
            .min()
    }

    /// The script of `command` that may stand in its place, and whether that
    /// runs in the global namespace.
    fn script_in_place(&self, span: Span) -> Option<(Span, bool)> {
        let commands = self.commands(self.slice(span), span.start());
        let [command] = commands.as_slice() else {
            return None;
        };
        let head = command.texts.first()?;
        let args = command_args(command);
        let bodies = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Body);
        let last = args.len();
        if bodies != [last.checked_sub(1)?] || !is_braced(command, last) {
            return None;
        }
        let word = *word_spans(command, command.span.end()).last()?;
        let text = self.slice(word);
        let inner = text.strip_prefix('{')?.strip_suffix('}')?;
        // A comment at its end would go on behind it.
        let last_line = inner.rsplit('\n').next()?;
        let mut commands = last_line.split([';', '{', '[']);
        if commands.any(|text| text.trim_start().starts_with('#')) {
            return None;
        }
        let start = word.start() + 1;
        let script = Span::new(start, start + u32::try_from(inner.len()).ok()?);
        let global = *self.namespace_of(command) == *"::";
        (global || self.calls_builtins_only(script)).then_some((script, global))
    }

    /// Whether each command of `script`, which a namespace may have replaced, is
    /// a builtin.
    fn calls_builtins_only(&self, script: Span) -> bool {
        self.index().definers.iter().all(|definer| {
            definer.caller.is_none() || !script.as_range().contains(&(definer.start() as usize))
        })
    }

    /// The text of `script` without what it runs in another frame.
    fn without_other_frames(&self, script: Span) -> String {
        let text = self.slice(script);
        let mut own = text.as_bytes().to_vec();
        let inner = self.index().elsewhere.iter();
        for command in
            inner.filter(|command| script.as_range().contains(&(command.start() as usize)))
        {
            let from = (command.start() - script.start()) as usize;
            let to = ((command.end() - script.start()) as usize).min(own.len());
            own[from..to].fill(b' ');
        }
        String::from_utf8(own).unwrap_or_else(|_| text.to_owned())
    }
}

/// Spell each word `::name` of `script` as `name`, which the solver follows.
fn spell_bare(script: &mut [u8], name: &str) {
    let global = format!("::{name}");
    let part = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':');
    for at in 0..script.len().saturating_sub(global.len()) {
        let end = at + global.len();
        let is_word = at > 0 && script[at - 1].is_ascii_whitespace();
        if is_word && script[at..end] == *global.as_bytes() && !script.get(end).is_some_and(part) {
            script[at..at + 2].fill(b' ');
        }
    }
}

/// Leave of `outer` in `source` only `inner`.
fn blank_around(source: &mut [u8], outer: Span, inner: Span) {
    let kept = inner.as_range();
    for at in outer.as_range().filter(|at| !kept.contains(at)) {
        if !source[at].is_ascii_whitespace() {
            source[at] = b' ';
        }
    }
}
