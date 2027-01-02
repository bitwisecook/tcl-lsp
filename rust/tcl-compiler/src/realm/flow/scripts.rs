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

use tcl_registry::ArgRole;
use tcl_registry::frame_effect::FrameEffectSpec;
use tcl_registry::hover::ScriptTiming;
use tcl_syntax::case_list::{CaseListShape, split_case_list};
use tcl_syntax::list::{find_element, split_list_in};

use super::super::{FactBinding, Reading, is_static_name};
use super::{
    Acting, Arm, MAX_CALLS, Next, Scan, Stops, Values, Walk, Written, literal_word, script_of,
    script_word,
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
                        word: None,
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
        let walk = Walk { stops, ..walk };
        let end = seg.argv[word + 1].span.end();
        if let Some(lambda) = script_word(seg, word + 1).and_then(lambda_body) {
            self.run_lambda(seg, word + 2, end, &lambda, walk);
            return true;
        }
        let start = seg.argv[0].span.start();
        for text in self.computed_scripts(seg, word + 1..word + 2) {
            if let Some(lambda) = lambda_body((&text, start)) {
                let walk = Walk {
                    placed: false,
                    ..walk
                };
                self.may_run_computed(seg, |scan| {
                    scan.run_lambda(seg, word + 2, end, &lambda, walk);
                });
            }
        }
        self.any_procedure(seg, walk);
        true
    }

    /// Follow `lambda`, which gets the words of `seg` from `first` on.
    fn run_lambda(
        &mut self,
        seg: &SegmentedCommand,
        first: usize,
        end: u32,
        lambda: &Lambda<'_>,
        walk: Walk<'_>,
    ) {
        let arguments = if self.reads_values() {
            let parameters = self.parameter_list(lambda.parameters);
            self.bind(&parameters, seg, first)
        } else {
            Vec::new()
        };
        self.with_arguments(arguments, |scan| {
            scan.in_namespace(&lambda.namespace, end, lambda.script, walk);
        });
    }

    /// Follow what the command `seg` may be, where its head is computed or it
    /// expands a list.
    pub(super) fn computed_command(&mut self, seg: &SegmentedCommand, walk: Walk<'_>) {
        let commands = self.computed_commands(seg);
        self.may_run_each(seg, commands, walk);
    }

    /// Follow the scripts that `word` may hold and, as there may be others, any
    /// procedure.
    pub(super) fn computed_script(&mut self, seg: &SegmentedCommand, word: usize, walk: Walk<'_>) {
        let scripts = self.computed_scripts(seg, word..word + 1);
        self.may_run_each(seg, scripts, walk);
        self.any_procedure(seg, walk);
    }

    /// Follow a script that `seg` evaluates in the namespace `name`, where one
    /// of the two is computed.
    pub(super) fn computed_in_namespace(
        &mut self,
        seg: &SegmentedCommand,
        name: Option<&str>,
        walk: Walk<'_>,
    ) {
        if let Some(name) = name {
            let end = seg.span.end();
            let start = seg.argv[0].span.start();
            for text in self.computed_scripts(seg, 3..seg.texts.len()) {
                let walk = Walk {
                    placed: false,
                    ..walk
                };
                self.may_run_computed(seg, |scan| {
                    scan.in_namespace(name, end, (&text, start), walk);
                });
            }
        }
        self.any_procedure(seg, walk);
    }

    fn may_run_each(&mut self, seg: &SegmentedCommand, scripts: Vec<String>, walk: Walk<'_>) {
        let start = seg.argv[0].span.start();
        for text in scripts {
            let walk = Walk {
                placed: false,
                ..walk
            };
            self.may_run_computed(seg, |scan| {
                scan.written((&text, start), walk);
            });
        }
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
        let (namespace, variables) = self.frame_at(level);
        let end = seg.span.end();
        let Some((text, start)) = (first..seg.texts.len())
            .map(|word| script_of(seg, word))
            .collect::<Option<Vec<_>>>()
            .filter(|words| !words.is_empty())
            .map(|words| {
                let texts: Vec<&str> = words.iter().map(|(text, _)| *text).collect();
                (texts.join(" "), words[0].1)
            })
        else {
            let start = seg.argv[0].span.start();
            for text in self.computed_scripts(seg, first..seg.texts.len()) {
                let walk = Walk {
                    placed: false,
                    ..walk
                };
                self.may_run_computed(seg, |scan| {
                    scan.with_variables_of(variables, |scan| {
                        scan.in_namespace(&namespace, end, (&text, start), walk);
                    });
                });
            }
            self.any_procedure(seg, walk);
            return;
        };
        let walk = Walk {
            placed: walk.placed && words.len() == 1,
            ..walk
        };
        let follow = |scan: &mut Self| {
            scan.with_variables_of(variables, |scan| {
                scan.in_namespace(&namespace, end, (&text, start), walk);
            });
        };
        if words.len() == 1 {
            follow(self);
        } else {
            self.at_statement(seg, follow);
        }
    }

    /// Remember the scripts that `seg` registers for later, and follow them as
    /// scripts that may run from here on.
    pub(super) fn register(&mut self, seg: &SegmentedCommand, resolved: &str, walk: Walk<'_>) {
        if self.map.reading == Reading::Reports {
            return;
        }
        let registers = self.registers(seg, resolved);
        if registers.is_empty() {
            return;
        }
        let last = seg.texts.len() - 1;
        if registers.substitutes
            && let Some(text) = literal_word(seg, last)
        {
            let at = seg.argv[0].span.start();
            self.may_run(seg, |scan| scan.substituted(text, walk, at));
        }
        let joined = match registers.joined {
            _ if registers.only_binds => return,
            Some(word) => self.computed_scripts(seg, word + 1..seg.texts.len()),
            None => Vec::new(),
        };
        if registers.scripts.is_empty() && joined.is_empty() {
            return;
        }
        let known = self.later.scripts.len();
        let start = seg.argv[0].span.start();
        let mut scripts: Vec<Option<(String, u32)>> = Vec::new();
        let mut built: Vec<(String, u32)> = Vec::new();
        for &word in &registers.scripts {
            if let Some(text) = literal_word(seg, word + 1) {
                scripts.push(Some((text.to_owned(), seg.argv[word + 1].span.start())));
                continue;
            }
            scripts.push(None);
            let computed = self.computed_scripts(seg, word + 1..word + 2);
            built.extend(computed.into_iter().map(|text| (text, start)));
        }
        built.extend(joined.into_iter().map(|text| (text, start)));
        scripts.extend(built.iter().cloned().map(Some));
        for script in scripts {
            if !self.later.scripts.contains(&script) {
                if script.as_ref().is_some_and(|script| built.contains(script)) {
                    self.later.built.insert(self.later.scripts.len());
                }
                self.later.scripts.push(script);
            }
        }
        self.run_later(known, seg, walk);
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
            if !self.acts(&text) {
                continue;
            }
            let run = |scan: &mut Self| scan.later_script((&text, start), walk);
            if self.later.built.contains(&(next - 1)) {
                self.may_run_computed(seg, run);
            } else {
                self.may_run(seg, run);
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
        self.with_variables_of(0, |scan| {
            scan.in_namespace("::", script.1, script, walk);
        });
    }

    /// Whether `text` holds the name of a command that may change a binding.
    pub(super) fn acts(&self, text: &str) -> bool {
        self.acting_in(text, |acting| {
            acting
                .mutators
                .iter()
                .any(|&at| self.mutators[at].acts_in(text, self.registry))
                || acting
                    .names
                    .iter()
                    .any(|name| super::mentions_word(text, name, |_| true))
        })
    }

    /// Whether `accepts` holds for the commands that one of the words of `text`
    /// starts the name of. One pass over the text finds them all.
    fn acting_in(&self, text: &str, accepts: impl Fn(&Acting) -> bool) -> bool {
        let outside = |c: char| !c.is_alphanumeric() && c != '_';
        // A name such as `-x` starts with no word.
        let words = text.split(outside).filter(|word| !word.is_empty());
        let mut seen: Vec<&str> = Vec::new();
        std::iter::once("").chain(words).any(|word| {
            let Some(acting) = self.acting.get(word) else {
                return false;
            };
            if seen.contains(&word) {
                return false;
            }
            seen.push(word);
            accepts(acting)
        })
    }

    /// The words that each call in `text` gives a command that may change a
    /// binding, up to a script.
    fn named_by_rebinding<'t>(&self, text: &'t str) -> Vec<&'t str> {
        let heads = self.mutators.iter().map(|mutator| &mutator.name[..]);
        let mut named = Vec::new();
        // A procedure rebinds what it is given only under a computed name.
        let callers = self
            .effective_names
            .iter()
            .filter(|_| self.values == Values::Names);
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

    pub(super) fn rebinds_in(&self, text: &str) -> bool {
        self.acting_in(text, |acting| {
            let mut mutators = acting.mutators.iter();
            mutators.any(|&at| self.mutators[at].acts_in(text, self.registry))
        })
    }

    /// `seg` runs a command that the text does not show. For a rewrite it may
    /// be any procedure that changes a binding.
    pub(super) fn any_procedure(&mut self, seg: &SegmentedCommand, walk: Walk<'_>) {
        if self.map.reading == Reading::Reports
            || self.later.following_all
            || self.later.all_at == Some(self.news())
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
        self.later.all_at = Some(self.news());
        self.later.following_all = false;
    }

    /// How many facts were stated, without those that only repeat one.
    const fn news(&self) -> u32 {
        self.map.stated - self.later.repeated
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

    /// [`Self::may_run`] for what the values of variables give. Its calls are
    /// counted by themselves, so that they take none from what is written.
    pub(super) fn may_run_computed(&mut self, seg: &SegmentedCommand, run: impl FnOnce(&mut Self)) {
        let outermost = !self.later.counting;
        if outermost {
            std::mem::swap(&mut self.later.calls, &mut self.later.computed_calls);
        }
        self.may_run(seg, run);
        if outermost {
            std::mem::swap(&mut self.later.calls, &mut self.later.computed_calls);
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
        let doubting = std::mem::replace(&mut self.map.doubting, true);
        for at in 0..bodies {
            let body = u32::try_from(at).unwrap_or(u32::MAX);
            let to_read = at >= known_bodies || self.body_text(body).is_some_and(calls_new);
            if to_read && !self.active.contains(&body) && self.changes_bindings(body) {
                self.may_follow(seg, |scan| {
                    scan.with_variables_of(0, |scan| {
                        scan.with_arguments(Vec::new(), |scan| {
                            scan.body_of(body, Stops::ALL, 0, false);
                        });
                    });
                });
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
        self.calls = calls;
        self.later.following = following;
        self.later.following_all = false;
        self.map.doubting = doubting;
    }

    /// The call `seg` of `body` isn't followed, and may rebind what it names.
    pub(super) fn doubt_arguments(&mut self, seg: &SegmentedCommand, body: u32) {
        if self.values != Values::Names || !self.changes_bindings(body) {
            return;
        }
        let at = seg.argv[0].span.start();
        let arguments = self.arguments(seg, body);
        if arguments.iter().any(|(_, known)| known.more) {
            self.give_up(at, |_| true);
        }
        for value in arguments.iter().flat_map(|(_, known)| &known.values) {
            let names = split_list_in(value, self.config.escapes).unwrap_or_default();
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
        if self.values == Values::Names {
            let (values, _) = self.variables.all();
            self.doubt(values.iter().map(AsRef::as_ref), at);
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

/// A lambda whose text is its value.
struct Lambda<'s> {
    parameters: &'s str,
    script: Written<'s>,
    namespace: String,
}

fn lambda_body((text, start): Written<'_>) -> Option<Lambda<'_>> {
    let params = find_element(text, 0).ok()??;
    let body = find_element(text, params.next).ok()??;
    let namespace = find_element(text, body.next).ok()?;
    let namespace = namespace.map_or("", |it| &text[it.value]);
    let script = element(text, start, body.value.start, body.value.end, body.braced)?;
    Some(Lambda {
        parameters: &text[params.value],
        script,
        namespace: tcl_syntax::naming::qualify("::", namespace),
    })
}

fn offset(start: u32, more: usize) -> u32 {
    start.saturating_add(u32::try_from(more).unwrap_or(u32::MAX))
}

/// The script in a list element, where its text is its value.
fn element(list: &str, start: u32, from: usize, to: usize, braced: bool) -> Option<Written<'_>> {
    let text = list.get(from..to)?;
    (braced || !text.contains(['\\', '"'])).then(|| (text, offset(start, from)))
}
