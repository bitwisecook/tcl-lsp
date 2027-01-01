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
//! Scripts that a command holds other than as a word that is a body: the arms
//! of a case list, a lambda, a script for another frame and one that runs at
//! a time the document does not show.

use std::collections::BTreeSet;

use tcl_registry::frame_effect::{FrameEffectSpec, FrameLevel};
use tcl_registry::hover::ScriptTiming;
use tcl_registry::{ArgRole, Traits};
use tcl_syntax::case_list::{CaseListShape, split_case_list};
use tcl_syntax::list::{find_element, split_list_in};

use super::super::{FactBinding, Reading, is_static_name};
use super::{
    Arm, MAX_CALLS, Next, Scan, Stops, Walk, Written, literal_word, script_of, script_word,
};
use crate::segmenter::SegmentedCommand;
use crate::tcl_expr_eval::EnvValue;

impl Scan<'_> {
    /// Follow the arms of a case list such as `switch`, of which one may run.
    pub(super) fn case_list(
        &mut self,
        seg: &SegmentedCommand,
        resolved: &str,
        args: &[&str],
        walk: Walk<'_>,
    ) -> Option<Next> {
        let (case, call) =
            self.registry
                .case_invocation(resolved, args, self.registry.own_surface_query())?;
        // The pattern of each clause where it is literal, and its body.
        let mut clauses: Vec<(Option<&str>, Option<Arm<'_>>)> = Vec::new();
        if let Some(word) = call.clause_list_index {
            let (list, start) = script_word(seg, word + 1)?;
            let shape = CaseListShape {
                clause_flags: case.clause_flags,
                clause_value_flags: case.clause_value_flags,
            };
            for clause in split_case_list(list, &shape) {
                let pattern = clause.pattern.map(|it| &list[it.content_range()]);
                let body = clause.body.map(|body| {
                    let range = body.content_range();
                    let script = element(list, start, range.start, range.end, body.braced);
                    Arm {
                        end: offset(start, body.end),
                        script,
                        stops: walk.stops,
                    }
                });
                clauses.push((pattern, body));
            }
        } else {
            for clause in case.inline_clauses(args, call.inline_clause_start?)? {
                clauses.push((
                    literal_word(seg, clause.pattern_index + 1),
                    clause
                        .body_index
                        .map(|word| Arm::of_word(seg, word + 1, walk.stops)),
                ));
            }
        }
        let skips = clauses
            .last()
            .and_then(|(pattern, _)| *pattern)
            .is_none_or(|pattern| !case.keyword_patterns.contains(&pattern));
        let arms: Vec<Arm<'_>> = clauses
            .into_iter()
            .filter_map(|(_, body)| body)
            .filter(|arm| {
                arm.script.is_none() || arm.script.map(|(text, _)| text) != case.fallthrough_body
            })
            .collect();
        if arms.is_empty() {
            return Some(Next::Runs);
        }
        Some(self.choose(seg, arms, skips, walk, Next::Runs))
    }

    /// The command that the variable in the head of `seg` was just given.
    pub(super) fn given_head(&self, seg: &SegmentedCommand) -> Option<String> {
        if self.map.reading == Reading::Reports
            || seg.argv[0].kind != tcl_lexer::TokenType::Var
            || seg.single_token_word.first() != Some(&true)
        {
            return None;
        }
        let name = seg.texts[0].strip_prefix('$')?;
        let name = name
            .strip_prefix('{')
            .and_then(|name| name.strip_suffix('}'))
            .unwrap_or(name);
        match self.literals.get(name)? {
            EnvValue::Str(command) if is_static_name(command) => Some(command.clone()),
            _ => None,
        }
    }

    /// Follow a lambda that `seg` runs at once. Its frame is its own, in the
    /// namespace it names.
    pub(super) fn lambda(
        &mut self,
        seg: &SegmentedCommand,
        resolved: &str,
        args: &[&str],
        walk: Walk<'_>,
    ) -> bool {
        let surface = self.registry.own_surface_query();
        let Some(&word) = self
            .registry
            .arg_indices_for_role(resolved, args, ArgRole::LambdaLiteral)
            .iter()
            .find(|&&word| {
                self.registry.script_timing(resolved, args, word, surface)
                    == Some(ScriptTiming::SameInvocation)
            })
        else {
            return false;
        };
        let stops = Stops {
            loops: walk.stops.errors,
            returns: true,
            errors: walk.stops.errors,
        };
        match script_word(seg, word + 1).and_then(lambda_body) {
            Some((script, namespace)) => {
                let end = seg.argv[word + 1].span.end();
                self.in_namespace(&namespace, end, script, Walk { stops, ..walk });
            }
            None => self.any_procedure(seg, walk),
        }
        true
    }

    /// Follow the script that `uplevel` runs in a frame further up.
    pub(super) fn in_selected_frame(
        &mut self,
        seg: &SegmentedCommand,
        args: &[&str],
        effect: FrameEffectSpec,
        walk: Walk<'_>,
    ) {
        let (level, words) = effect.resolve_in(args, self.registry);
        let first = seg.texts.len() - words.len();
        let Some((text, start)) = (first..seg.texts.len())
            .map(|word| script_of(seg, word))
            .collect::<Option<Vec<_>>>()
            .filter(|words| !words.is_empty())
            .map(|words| {
                let texts: Vec<&str> = words.iter().map(|(text, _)| *text).collect();
                (texts.join(" "), words[0].1)
            })
        else {
            self.any_procedure(seg, walk);
            return;
        };
        let up = |levels: usize| {
            let frame = self.frames.len().checked_sub(levels + 1)?;
            self.frames.get(frame).cloned()
        };
        let namespace = match level {
            FrameLevel::Relative(levels) => up(levels as usize),
            FrameLevel::Absolute(0) | FrameLevel::Dynamic => None,
            FrameLevel::Absolute(frame) => self.frames.get(frame as usize - 1).cloned(),
        };
        let namespace = namespace.unwrap_or_else(|| "::".to_owned());
        let end = seg.span.end();
        if words.len() == 1 {
            self.in_namespace(&namespace, end, (&text, start), walk);
        } else {
            self.at_statement(seg, |scan| {
                scan.in_namespace(
                    &namespace,
                    end,
                    (&text, start),
                    Walk {
                        placed: false,
                        ..walk
                    },
                );
            });
        }
    }

    /// Remember the scripts that `seg` registers for later, and follow them as
    /// scripts that may run from here on.
    pub(super) fn register(
        &mut self,
        seg: &SegmentedCommand,
        resolved: &str,
        args: &[&str],
        walk: Walk<'_>,
    ) {
        if self.map.reading == Reading::Reports {
            return;
        }
        let surface = self.registry.own_surface_query();
        let words = self
            .registry
            .callback_script_indices(resolved, args, surface);
        // Such as the command that `lsort` compares with.
        let prefixes = self.registry.command_prefixes(resolved, args);
        let now = self.run_now(resolved, args);
        let traits =
            self.registry
                .invocation_traits(resolved, args, self.registry.own_surface_query());
        if traits.contains(Traits::PERFORMS_SUBSTITUTION)
            && let Some(text) = literal_word(seg, args.len())
        {
            let at = seg.argv[0].span.start();
            self.may_run(seg, |scan| scan.substituted(text, walk, at));
        }
        // One such as `interp alias` runs nothing, one such as `coroutine` does.
        let only_binds = !traits.contains(Traits::INVOKES_TRAILING_WORDS)
            && crate::alias::command_table_transitions(self.registry, resolved, seg.args())
                .command_bindings()
                .next()
                .is_some();
        if only_binds || (words.is_empty() && prefixes.is_empty() && now.is_empty()) {
            return;
        }
        let known = self.later.scripts.len();
        let prefixes = prefixes.into_iter().map(|(word, _)| word);
        for word in prefixes.chain(words).chain(now) {
            let text = literal_word(seg, word + 1);
            let script = text.map(|text| (text.to_owned(), seg.argv[word + 1].span.start()));
            if !self.later.scripts.contains(&script) {
                self.later.scripts.push(script);
            }
        }
        self.run_later(known, seg, walk);
    }

    /// The words that a command such as `time` runs as scripts at once, where
    /// it gives no frame for them.
    fn run_now(&self, resolved: &str, args: &[&str]) -> Vec<usize> {
        let surface = self.registry.own_surface_query();
        let framed = self.registry.get(resolved).is_none_or(|spec| {
            spec.frame_effect.is_some()
                || spec.definition_body.is_some()
                || self
                    .registry
                    .invocation_traits(resolved, args, surface)
                    .contains(Traits::BODY_RUNS_IN_OWN_FRAME)
        });
        if framed {
            return Vec::new();
        }
        self.registry
            .arg_indices_for_role(resolved, args, ArgRole::Body)
    }

    /// Follow the scripts registered for later, from number `next` on. After a
    /// change of the procedures that is all of them, as they may call it.
    pub(super) fn run_later(&mut self, mut next: usize, seg: &SegmentedCommand, walk: Walk<'_>) {
        if self.later.following || next >= self.later.scripts.len() {
            return;
        }
        if self.later.calls >= MAX_CALLS {
            self.read_all(seg, walk);
            return;
        }
        self.later.following = true;
        // A script may register another, or itself again.
        while let Some(script) = self.later.scripts.get(next).cloned() {
            next += 1;
            let Some((text, start)) = script else {
                self.any_procedure(seg, walk);
                continue;
            };
            if self.acts(&text) {
                self.may_run(seg, |scan| scan.later_script((&text, start), walk));
            }
        }
        self.later.following = false;
    }

    fn later_script(&mut self, script: Written<'_>, walk: Walk<'_>) {
        let walk = Walk {
            placed: false,
            stops: Stops::ALL,
            ..walk
        };
        self.in_namespace("::", script.1, script, walk);
    }

    fn acts(&self, text: &str) -> bool {
        self.rebinds_in(text)
            || self
                .effective_names
                .iter()
                .any(|name| super::mentions_word(text, name, |_| true))
    }

    /// The words that each call in `text` gives a command that may change a
    /// binding, up to a script.
    fn named_by_rebinding<'t>(&self, text: &'t str) -> Vec<&'t str> {
        let heads = self.mutators.iter().map(|mutator| &mutator.name[..]);
        let mut named = Vec::new();
        // A procedure rebinds what it is given only under a computed name.
        let callers = self.effective_names.iter().filter(|_| self.computes_names);
        for head in heads.chain(callers.map(String::as_str)) {
            super::mentions_word(text, head, |rest| {
                let before = &text[..text.len() - rest.len() - head.len()];
                let before = before.trim_end_matches([' ', '\t', ':']);
                if !before.is_empty() && !before.ends_with(['{', '[', ';', '"', '\n']) {
                    return false;
                }
                let line = rest.split(['\n', ';', ']']).next().unwrap_or_default();
                let words = line.split_whitespace();
                let plain = words.take_while(|word| !word.starts_with('{') || word.ends_with('}'));
                named.extend(plain.map(|word| word.trim_matches(['{', '}', '"'])));
                false
            });
        }
        named
    }

    fn rebinds_in(&self, text: &str) -> bool {
        self.mutators
            .iter()
            .any(|mutator| mutator.acts_in(text, self.registry))
    }

    /// `seg` runs a command that the text does not show. For a rewrite it may
    /// be any procedure that changes a binding.
    pub(super) fn any_procedure(&mut self, seg: &SegmentedCommand, walk: Walk<'_>) {
        if self.map.reading == Reading::Reports
            || self.later.following_all
            || self.later.all_at == Some(self.map.stated)
        {
            return;
        }
        if self.later.calls >= MAX_CALLS {
            self.read_all(seg, walk);
            return;
        }
        self.later.following_all = true;
        let mut bodies: Vec<u32> = self
            .procedures
            .values()
            .flat_map(|callees| callees.bodies.iter().copied().flatten())
            .collect();
        bodies.sort_unstable();
        bodies.dedup();
        bodies.retain(|body| !self.active.contains(body) && self.changes_bindings(*body));
        for body in bodies {
            self.may_run(seg, |scan| scan.call(body, seg, walk));
        }
        self.later.all_at = Some(self.map.stated);
        self.later.following_all = false;
    }

    /// Follow what `run` follows as something that may run at `seg`.
    pub(super) fn may_run(&mut self, seg: &SegmentedCommand, run: impl FnOnce(&mut Self)) {
        // What may run in turn counts with what runs it.
        let outermost = !std::mem::replace(&mut self.later.counting, true);
        let calls = self.calls;
        if outermost {
            self.calls = self.later.calls;
        }
        self.calls = (self.calls + 1).min(MAX_CALLS);
        self.may_follow(seg, run);
        if outermost {
            self.later.calls = std::mem::replace(&mut self.calls, calls);
            self.later.counting = false;
        }
    }

    /// No more calls are followed. For a rewrite, all that changes a binding
    /// may run at `seg` and from there on, so read each once without the calls
    /// in it.
    pub(super) fn read_all(&mut self, seg: &SegmentedCommand, walk: Walk<'_>) {
        let (scripts, bodies) = (self.later.scripts.len(), self.map.bodies.len());
        let read = (scripts, bodies, self.effective_names.len());
        if self.map.reading == Reading::Reports
            || self.later.following_all
            || self.later.read == read
        {
            return;
        }
        let (known_scripts, known_bodies, known_names) =
            std::mem::replace(&mut self.later.read, read);
        // What was read before matters again only if it may call a new one.
        let names = self.effective_names[known_names..].to_vec();
        let calls_new = |text: &str| {
            let mut names = names.iter();
            names.any(|name| super::mentions_word(text, name, |_| true))
        };
        self.later.following_all = true;
        let following = std::mem::replace(&mut self.later.following, true);
        let calls = std::mem::replace(&mut self.calls, MAX_CALLS);
        let values = std::mem::take(&mut self.values);
        let doubting = std::mem::replace(&mut self.map.doubting, true);
        for at in 0..bodies {
            let body = u32::try_from(at).unwrap_or(u32::MAX);
            let to_read = at >= known_bodies || self.body_text(body).is_some_and(calls_new);
            if to_read && !self.active.contains(&body) && self.changes_bindings(body) {
                self.may_follow(seg, |scan| scan.body_of(body, Stops::ALL, 0, false));
            }
        }
        for at in 0..scripts {
            if let Some(script) = &self.later.scripts[at]
                && (at >= known_scripts || calls_new(&script.0))
                && self.acts(&script.0)
            {
                let script = script.clone();
                let walk = Walk { depth: 0, ..walk };
                self.may_follow(seg, |scan| scan.later_script((&script.0, script.1), walk));
            }
        }
        self.values = values;
        self.calls = calls;
        self.later.following = following;
        self.later.following_all = false;
        self.map.doubting = doubting;
    }

    /// The call `seg` of `body` isn't followed, and may rebind what it names.
    pub(super) fn doubt_arguments(&mut self, seg: &SegmentedCommand, body: u32) {
        if !self.computes_names || !self.changes_bindings(body) {
            return;
        }
        let at = seg.argv[0].span.start();
        let (values, more) = self.arguments(seg, body).all();
        if more {
            self.give_up(at, |_| true);
        }
        for value in values {
            let names = split_list_in(&value, self.config.escapes).unwrap_or_default();
            self.doubt(names.iter().map(AsRef::as_ref), at);
        }
    }

    /// Any registry command among `names` may be another one from `at` on.
    fn doubt<'n>(&mut self, names: impl Iterator<Item = &'n str>, at: u32) {
        for name in names.map(|name| name.trim_start_matches(':')) {
            if self.registry.get(name).is_none() {
                continue;
            }
            self.map.record(name, FactBinding::Ambiguous, at);
            for name in [name.to_owned(), format!("::{name}")] {
                self.map
                    .record_in_scope(&name, FactBinding::Ambiguous, at, None);
                self.map.doubts.insert(name);
            }
        }
    }

    /// `seg` is nested too deeply to follow what it holds.
    pub(super) fn too_deep(&mut self, seg: &SegmentedCommand, walk: Walk<'_>) {
        let acting: Vec<&String> = seg.texts.iter().filter(|text| self.acts(text)).collect();
        if acting.is_empty() {
            return;
        }
        self.map.cut_off = true;
        if self.map.reading == Reading::Reports {
            return;
        }
        self.read_all(seg, walk);
        let at = seg.argv[0].span.start();
        for text in acting {
            let named: Vec<&str> = self.named_by_rebinding(text);
            self.doubt(named.into_iter(), at);
        }
        if self.computes_names {
            let (values, _) = self.values.clone().all();
            self.doubt(values.iter().map(String::as_str), at);
        }
    }

    /// The names that change at `at` aren't all known. For a rewrite, each
    /// command that the document names and `may_change` accepts may be another
    /// one from here on.
    pub(super) fn give_up(&mut self, at: u32, may_change: impl Fn(&str) -> bool) {
        if self.map.reading == Reading::Reports {
            return;
        }
        let bound = self.map.facts.iter().flat_map(|(name, facts)| {
            let scopes = facts.iter().map(|fact| fact.scope);
            scopes.map(|scope| (name.clone(), scope))
        });
        let named = self
            .source
            .split(|c: char| c.is_whitespace() || "{}[]\";$".contains(c))
            .map(|word| word.trim_start_matches(':'))
            .filter(|word| self.registry.get(word).is_some())
            .flat_map(|word| [(word.to_owned(), None), (format!("::{word}"), None)]);
        let slots: BTreeSet<(String, Option<u32>)> = bound
            .chain(named)
            .filter(|(name, _)| !self.map.doubts.contains(name) && may_change(name))
            .collect();
        for (name, scope) in slots {
            self.map.doubts.insert(name.clone());
            self.map
                .record_in_scope(&name, FactBinding::Ambiguous, at, scope);
        }
    }

    fn may_follow(&mut self, seg: &SegmentedCommand, run: impl FnOnce(&mut Self)) {
        self.at_statement(seg, |scan| {
            let fork = scan.fork();
            run(scan);
            let outcome = scan.outcome(&fork, false);
            scan.settle(fork, vec![outcome], true, seg.argv[0].span.start());
        });
    }

    /// Run `follow` with what it states placed at `seg`.
    fn at_statement(&mut self, seg: &SegmentedCommand, follow: impl FnOnce(&mut Self)) {
        let readers = self.cursor().readers.clone();
        for reader in &mut self.cursor().readers {
            reader.at.get_or_insert(seg.argv[0].span.start());
        }
        follow(self);
        self.cursor().readers = readers;
    }

    /// Follow `script` in a frame of `namespace` that ends at `end`.
    fn in_namespace(&mut self, namespace: &str, end: u32, script: Written<'_>, walk: Walk<'_>) {
        let index = (namespace != "::")
            .then(|| {
                self.map
                    .open_namespace(&mut self.imports.namespace_indices, namespace)
            })
            .flatten();
        self.in_frame(namespace, index, end, |scan| {
            let walk = Walk {
                enclosing: namespace,
                ..walk
            };
            scan.written(script, walk);
        });
    }
}

/// The body of a lambda whose text is its value, and its namespace.
fn lambda_body((text, start): Written<'_>) -> Option<(Written<'_>, String)> {
    let params = find_element(text, 0).ok()??;
    let body = find_element(text, params.next).ok()??;
    let namespace = find_element(text, body.next).ok()?;
    let namespace = namespace.map_or("", |it| &text[it.value]);
    let script = element(text, start, body.value.start, body.value.end, body.braced)?;
    Some((script, tcl_syntax::naming::qualify("::", namespace)))
}

fn offset(start: u32, more: usize) -> u32 {
    start.saturating_add(u32::try_from(more).unwrap_or(u32::MAX))
}

/// The script in a list element, where its text is its value.
fn element(list: &str, start: u32, from: usize, to: usize, braced: bool) -> Option<Written<'_>> {
    let text = list.get(from..to)?;
    (braced || !text.contains(['\\', '"'])).then(|| (text, offset(start, from)))
}
