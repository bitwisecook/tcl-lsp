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

//! `NAME destroy` retires the command `NAME` (#3224).
//!
//! An object's inherited `destroy` deletes its command exactly as
//! `rename NAME {}` does, so it is recorded in the same tables.  An override
//! may leave the object alive, so the call counts only when nothing between
//! the receiver and the root object can answer the word: tclsh 8.6.18, 9.0.5
//! and 9.1.0 all still run `obj alpha` after `obj destroy` when the class has
//! `method destroy {} {}`.

use std::collections::{HashMap, HashSet};

use tcl_lexer::{LexerConfig, Span, SubstFlags, TokenType, command_subst_close};
use tcl_registry::hover::ScriptTiming;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use super::state::{Analyser, InterpreterExecution};
use super::types::{AnalysisResult, ClassDef};
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use crate::signature_scan::types::SignatureCommandInvocation;

/// A load-level `NAME destroy` the walk passed, judged once every class and
/// instance is known.
#[derive(Debug, Clone)]
pub(super) struct ObjectTeardown {
    command: String,
    method: String,
    namespace: String,
    offset: u32,
}

impl Analyser {
    /// Remember a straight-line call of the root object's destructive method.
    pub(super) fn note_object_teardown(
        &mut self,
        command: &str,
        args: &[String],
        namespace: &str,
        offset: u32,
    ) {
        let [word] = args else {
            return;
        };
        if self.execution() != InterpreterExecution::Definite
            || self.control_flow_body_depth > 0
            || crate::naming::is_dynamic_word(command)
            || !self
                .registry
                .as_deref()
                .and_then(|registry| registry.object_command_method(word))
                .is_some_and(|method| method.destructive && method.name == word)
        {
            return;
        }
        self.object_teardowns.push(ObjectTeardown {
            command: command.to_owned(),
            method: word.clone(),
            namespace: namespace.to_owned(),
            offset,
        });
    }

    /// Retire the command behind each noted teardown that provably reaches
    /// the root object's method.
    pub(super) fn retire_destroyed_objects(&mut self) {
        self.unseen_creation_sites = self.unseen_creation_sites();
        let teardowns = std::mem::take(&mut self.object_teardowns);
        if teardowns.is_empty() || self.registry.is_none() {
            return;
        }
        let family = ClassFamily::new(&self.result);
        for teardown in &teardowns {
            if self
                .result
                .offset_is_inside_any_definition_body(teardown.offset)
            {
                continue;
            }
            for name in self.torn_down_commands(teardown, &family) {
                self.result
                    .destroyed_commands
                    .insert(name.clone(), teardown.offset);
                self.record_command_deletion(name, teardown.offset);
            }
        }
        self.object_teardowns = teardowns;
    }

    /// Whether the load level destroys the object command `name`, which the
    /// walk knows nothing of, between two offsets.
    pub(super) fn is_torn_down_between(&self, name: &str, from: u32, to: u32) -> bool {
        self.object_teardowns.iter().any(|teardown| {
            from < teardown.offset
                && teardown.offset < to
                && !self
                    .result
                    .offset_is_inside_any_definition_body(teardown.offset)
                && [teardown.namespace.as_str(), "::"]
                    .iter()
                    .any(|namespace| crate::naming::qualify(namespace, &teardown.command) == name)
        })
    }

    /// Whether this document gives the object or class named `name` its own
    /// answer to the root object's destructive method, so that calling it
    /// proves nothing about the command.
    pub(super) fn object_overrides_teardown(&self, name: &str) -> bool {
        let result = &self.result;
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let tails = super::class_hierarchy::build_tail_index(result.all_classes.keys());
        let overridden_for_all = registry
            .object_command_destructors()
            .any(|method| root_class_may_answer(result, registry, method.name));
        if overridden_for_all {
            return true;
        }
        let answers = |class: &ClassDef, class_side: bool| {
            registry.object_command_destructors().any(|method| {
                if class_side {
                    result.class_object_may_answer(class, method.name)
                } else {
                    chain_may_answer(result, &tails, class, method.name)
                }
            })
        };
        if let Some(class) = result.all_classes.get(name) {
            return answers(class, true);
        }
        result
            .instance_command_bindings
            .iter()
            .filter(|binding| binding.qualified_name == name)
            .any(|binding| {
                touched_per_object(result, name, name)
                    || result
                        .all_classes
                        .get(&binding.class_q)
                        .is_some_and(|class| answers(class, false))
            })
    }

    /// Whether `word` deletes every object of `class`: it is the root object's
    /// destructive method, and nothing between the two answers it.
    pub(super) fn deletes_every_object_of(&self, class: &str, word: &str) -> bool {
        let result = &self.result;
        let Some((registry, class)) = (self.registry.as_deref()).zip(result.all_classes.get(class))
        else {
            return false;
        };
        // drift-ok: builds the index of class names, compares none
        let tails = super::class_hierarchy::build_tail_index(result.all_classes.keys());
        registry
            .object_command_method(word)
            .is_some_and(|method| method.destructive && method.name == word)
            && !root_class_may_answer(result, registry, word)
            && !chain_may_answer(result, &tails, class, word)
            && !chain_is_open(result, &tails, registry, class)
    }

    fn torn_down_commands(&self, teardown: &ObjectTeardown, family: &ClassFamily) -> Vec<String> {
        let at = teardown.offset;
        let Some(registry) = self.registry.as_deref() else {
            return Vec::new();
        };
        let result = &self.result;
        if root_class_may_answer(result, registry, &teardown.method) {
            return Vec::new();
        }
        // The paths that may be in force at the call have to agree on what it
        // destroys, and a computed one could lead anywhere.
        let mut outcomes = result
            .namespace_path_history
            .possible_paths(&teardown.namespace, at, None)
            .map(|path| {
                path.map_or_else(Vec::new, |path| {
                    self.torn_down_through(teardown, path, family, registry)
                })
            });
        let first = outcomes.next().unwrap_or_default();
        if outcomes.all(|other| other == first) {
            first
        } else {
            Vec::new()
        }
    }

    /// [`Self::torn_down_commands`] under one namespace path.
    fn torn_down_through(
        &self,
        teardown: &ObjectTeardown,
        path: &[String],
        family: &ClassFamily,
        registry: &CommandRegistry,
    ) -> Vec<String> {
        let at = teardown.offset;
        let result = &self.result;
        let candidates = crate::naming::command_resolution_candidates(
            &teardown.namespace,
            path,
            &teardown.command,
        );
        for name in candidates {
            let class = result
                .all_classes
                .get(&name)
                .filter(|class| class.name_span.start() < at);
            let instance = result
                .instance_command_bindings
                .iter()
                .filter(|binding| binding.qualified_name == name && binding.creation_offset < at)
                .max_by_key(|binding| binding.creation_offset);
            if result.all_procs.contains_key(&name)
                || result.command_aliases.contains_key(&name)
                || result.renamed_commands.contains_key(&name)
            {
                return Vec::new();
            }
            if let Some(class) = class {
                let inherited = !result.class_object_may_answer(class, &teardown.method)
                    && registry.get(&class.metaclass).is_some();
                return if inherited {
                    // Its subclasses are destroyed with it.
                    family
                        .with_subclasses(&name)
                        .into_iter()
                        .filter(|other| {
                            result
                                .all_classes
                                .get(other)
                                .is_some_and(|class| class.name_span.start() < at)
                        })
                        .collect()
                } else {
                    Vec::new()
                };
            }
            if let Some(binding) = instance {
                let inherited = binding.definite
                    && !touched_per_object(result, &name, &teardown.command)
                    && result
                        .all_classes
                        .get(&binding.class_q)
                        .is_some_and(|class| {
                            !chain_may_answer(result, &family.tails, class, &teardown.method)
                                && !chain_is_open(result, &family.tails, registry, class)
                        });
                return if inherited { vec![name] } else { Vec::new() };
            }
        }
        Vec::new()
    }

    /// The offsets of calls that may create a command the walk recorded no
    /// creation of (`oo::copy`, `source`, `K create $n`, a procedure that does
    /// one of these), so a command deleted before such a call may exist after
    /// it.
    fn unseen_creation_sites(&self) -> Vec<u32> {
        let Some(registry) = self.registry.as_deref() else {
            return Vec::new();
        };
        let result = &self.result;
        if result.retired_commands.is_empty() && self.object_teardowns.is_empty() {
            return Vec::new();
        }
        let bindings: HashSet<u32> = result
            .instance_command_bindings
            .iter()
            .map(|binding| binding.creation_offset)
            .collect();
        let stored = self.stored_scripts(registry);
        let runs_later = |at: u32| stored.iter().any(|s| s.start() <= at && at < s.end());
        let mut any_time = false;
        let mut sites = Vec::new();
        let mut load_calls: Vec<(u32, String)> = Vec::new();
        let mut callbacks: Vec<String> = Vec::new();
        let mut callers: HashMap<String, Vec<String>> = HashMap::new();
        let mut creating: Vec<String> = Vec::new();
        for call in &result.command_invocations {
            if call.existence_probe {
                continue;
            }
            let at = call.range.start();
            let in_body = super::scope::innermost_scope_is_callable(&result.global_scope, at);
            if !in_body && result.offset_is_inside_any_definition_body(at) {
                // A word of a class definition script, such as `superclass`.
                continue;
            }
            let body = || {
                result
                    .enclosing_definition_qualified_name(at)
                    .filter(|name| result.all_procs.contains_key(*name))
                    .unwrap_or(METHODS)
                    .to_owned()
            };
            match self.creation_by(registry, call, in_body) {
                Creation::Never => {}
                Creation::Possible if in_body => creating.push(body()),
                Creation::Possible if runs_later(at) => any_time = true,
                Creation::Possible if bindings.contains(&at) => {}
                Creation::Possible => sites.push(at),
                Creation::ByDefinition(callee) => {
                    if call.callback_arity.is_some() || call.is_mathfunc_call || runs_later(at) {
                        callbacks.push(callee.clone());
                    }
                    if in_body {
                        callers.entry(callee).or_default().push(body());
                    } else {
                        load_calls.push((at, callee));
                    }
                }
            }
        }
        let mut creators: HashSet<String> = HashSet::new();
        while let Some(name) = creating.pop() {
            if !creators.contains(&name) {
                creating.extend(callers.get(&name).into_iter().flatten().cloned());
                creators.insert(name);
            }
        }
        // A callback runs at a time the source does not show.
        any_time |= callbacks.iter().any(|name| creators.contains(name));
        sites.extend(
            load_calls
                .into_iter()
                .filter(|(_, callee)| any_time || creators.contains(callee))
                .map(|(at, _)| at),
        );
        if any_time {
            sites.extend(
                result
                    .command_invocations
                    .iter()
                    .map(|call| call.range.start()),
            );
        }
        sites.sort_unstable();
        sites
    }

    /// The scripts that registered commands keep to run later (`after 0
    /// {…}`, `trace add … {…}`), other than the bodies of definitions.
    fn stored_scripts(&self, registry: &CommandRegistry) -> Vec<Span> {
        let mut scripts = Vec::new();
        for call in &self.result.command_invocations {
            let keeps_script = registry.get(&call.name).is_some_and(|spec| {
                spec.traits.contains(Traits::DEFERS_BODY)
                    && !spec.traits.contains(Traits::INSTALLS_NAMED_DEFINITION)
            });
            if !keeps_script {
                continue;
            }
            let Some(command) = self.command_written_at(call.range.start()) else {
                continue;
            };
            let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
            scripts.extend(
                (0..args.len())
                    .filter(|&at| {
                        registry.script_timing(&call.name, &args, at, None)
                            == Some(ScriptTiming::Deferred)
                    })
                    .map(|at| command.argv[at + 1].span),
            );
        }
        scripts
    }

    fn creation_by(
        &self,
        registry: &CommandRegistry,
        call: &SignatureCommandInvocation,
        in_body: bool,
    ) -> Creation {
        let result = &self.result;
        let names: Vec<String> = call
            .resolved_qualified_name
            .iter()
            .chain(&call.resolution_candidates)
            .cloned()
            .chain([crate::naming::normalise_qualified_name(&call.name)])
            .map(|name| self.original_command_name(name))
            .collect();
        if call.is_mathfunc_call {
            return names
                .into_iter()
                .find(|name| result.all_procs.contains_key(name))
                .map_or(Creation::Never, Creation::ByDefinition);
        }
        let dynamic = crate::naming::is_dynamic_word(&call.name);
        if !dynamic
            && let Some(name) = names
                .iter()
                .find(|name| result.all_procs.contains_key(*name))
        {
            return Creation::ByDefinition(name.clone());
        }
        let word = call
            .subcommand_word
            .and_then(|span| self.source.get(span.start() as usize..span.end() as usize));
        let is_object = dynamic
            || result.created_instance_commands.contains(&call.name)
            || names
                .iter()
                .any(|name| result.all_classes.contains_key(name));
        if is_object && call.callback_arity.is_some() {
            return Creation::ByDefinition(METHODS.to_owned());
        }
        if is_object {
            let names_its_product = word.is_none_or(|word| {
                registry
                    .manufacturer_methods(word)
                    .any(|method| method.names_instance_at.is_some())
            });
            return if names_its_product {
                Creation::Possible
            } else {
                Creation::ByDefinition(METHODS.to_owned())
            };
        }
        let Some(spec) = registry.get(&call.name) else {
            return Creation::Possible;
        };
        let installs = spec
            .traits
            .intersects(Traits::INSTALLS_NAMED_DEFINITION.union(Traits::IS_OO_METACLASS));
        let defines_command = spec.defines_command_at.is_some()
            || word
                .and_then(|word| spec.resolve_subcommand(word))
                .is_some_and(|sub| sub.defines_command_at.is_some());
        // The walk records what a load-level definer installs.
        let shows_no_name = if installs { in_body } else { defines_command };
        if spec.traits.contains(Traits::LOADS_EXTERNAL_UNIT)
            || shows_no_name
            || self.runs_or_names_a_computed_word(registry, call)
        {
            Creation::Possible
        } else {
            Creation::Never
        }
    }

    /// The name `name` had before the document's renames and aliases gave the
    /// command the one it is called by.
    fn original_command_name(&self, mut name: String) -> String {
        for _ in 0..8 {
            let previous = self
                .result
                .renamed_commands
                .get(&name)
                .cloned()
                .or_else(|| {
                    self.result
                        .command_aliases
                        .get(&name)
                        .map(|alias| crate::naming::normalise_qualified_name(&alias.target))
                });
            match previous {
                Some(previous) if previous != name => name = previous,
                _ => break,
            }
        }
        name
    }

    /// Whether a registered command runs a script, or defines a command, that
    /// only a substituted word gives (`catch $script`, `proc $name …`).
    fn runs_or_names_a_computed_word(
        &self,
        registry: &CommandRegistry,
        call: &SignatureCommandInvocation,
    ) -> bool {
        let Some(command) = self.command_written_at(call.range.start()) else {
            return true;
        };
        let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
        let computed = |at: usize| {
            command
                .argv
                .get(at + 1)
                .is_some_and(|word| word.kind != TokenType::Str)
                && crate::naming::is_dynamic_word(args[at])
        };
        let of = |role| registry.arg_indices_for_role(&call.name, &args, role);
        let scripts = of(ArgRole::Body);
        let evaluates = registry
            .get(&call.name)
            .is_some_and(|spec| spec.traits.contains(Traits::DYNAMIC_EVAL_BODY));
        scripts.iter().any(|&at| computed(at))
            || of(ArgRole::Name).into_iter().any(computed)
            || (evaluates && scripts.is_empty() && (0..args.len()).any(computed))
    }

    /// The command whose first word starts at `start`.
    pub(super) fn command_written_at(&self, start: u32) -> Option<SegmentedCommand> {
        let source = self.source.as_bytes();
        let config = LexerConfig::from_grammar(self.profile.grammar);
        let from = start as usize;
        let bracket = from
            .checked_sub(1)
            .filter(|&open| source.get(open) == Some(&b'['))
            .and_then(|open| command_subst_close(source, open, SubstFlags::default(), config).ok())
            .map(|close| close - 1);
        let end = bracket.unwrap_or_else(|| script_line_end(source, from));
        segment_commands_with_offset_and_config(self.source.get(from..end)?, start, config)
            .into_iter()
            .next()
    }
}

/// Where the command line from `from` ends: the first newline outside braces,
/// or the brace that closes the script around it.
fn script_line_end(source: &[u8], from: usize) -> usize {
    let mut depth = 0_u32;
    let mut at = from;
    while let Some(&byte) = source.get(at) {
        match byte {
            b'\\' => at += 1,
            b'{' => depth += 1,
            b'}' | b'\n' if depth == 0 => return at,
            b'}' => depth -= 1,
            _ => {}
        }
        at += 1;
    }
    source.len()
}

/// Stands for every method body, whose receiver is not worked out here.
const METHODS: &str = "";

/// What a call can do to a command name the walk records no creation of.
enum Creation {
    Never,
    /// Only what this procedure of the document, or [`METHODS`], does.
    ByDefinition(String),
    Possible,
}

/// The document's classes by their direct subclasses.
struct ClassFamily {
    tails: HashMap<String, Vec<String>>,
    subclasses: HashMap<String, Vec<String>>,
}

impl ClassFamily {
    fn new(result: &AnalysisResult) -> Self {
        let tails = super::class_hierarchy::build_tail_index(result.all_classes.keys());
        let mut subclasses: HashMap<String, Vec<String>> = HashMap::new();
        for class in result.all_classes.values() {
            for parent in &class.superclasses {
                if let Some(parent) = super::class_hierarchy::resolve_class_name(
                    parent,
                    &class.qualified_name,
                    |candidate| result.all_classes.contains_key(candidate),
                    &tails,
                ) {
                    subclasses
                        .entry(parent)
                        .or_default()
                        .push(class.qualified_name.clone());
                }
            }
        }
        Self { tails, subclasses }
    }

    /// `name` and every class below it.
    fn with_subclasses(&self, name: &str) -> HashSet<String> {
        let mut found = HashSet::new();
        let mut queue = vec![name.to_owned()];
        while let Some(next) = queue.pop() {
            if found.contains(&next) {
                continue;
            }
            queue.extend(self.subclasses.get(&next).into_iter().flatten().cloned());
            found.insert(next);
        }
        found
    }
}

/// Whether this document gives a root class (`oo::define oo::object method
/// destroy`) its own `word`, which every object then inherits.
fn root_class_may_answer(result: &AnalysisResult, registry: &CommandRegistry, word: &str) -> bool {
    result.all_classes.values().any(|class| {
        (class.methods.contains_key(word) || !class.mixins.is_empty() || !class.filters.is_empty())
            && registry
                .get(&class.qualified_name)
                .is_some_and(|spec| spec.traits.contains(Traits::OBJECT_COMMAND_SURFACE))
    })
}

/// Whether an `oo::objdefine` reconfigured the object, under any spelling.
fn touched_per_object(result: &AnalysisResult, qualified: &str, written: &str) -> bool {
    std::iter::once(written)
        .chain(std::iter::once(qualified))
        .chain(
            qualified
                .match_indices("::")
                .map(|(at, _)| &qualified[at + 2..]),
        )
        .any(|key| {
            result.object_methods.contains_key(key) || result.object_member_state.contains_key(key)
        })
}

/// Whether a class on the chain may handle `word` before the root object does.
fn chain_may_answer(
    result: &AnalysisResult,
    tails: &HashMap<String, Vec<String>>,
    class: &ClassDef,
    word: &str,
) -> bool {
    result.class_chain_any_in(tails, class, |class, _| {
        class.methods.contains_key(word)
            || class.unexports.contains(word)
            || !class.filters.is_empty()
            || !class.mixins.is_empty()
    })
}

/// Whether the chain holds a class this document cannot see.
fn chain_is_open(
    result: &AnalysisResult,
    tails: &HashMap<String, Vec<String>>,
    registry: &CommandRegistry,
    class: &ClassDef,
) -> bool {
    result.class_chain_any_in(tails, class, |class, _| {
        registry
            .get(&class.metaclass)
            .and_then(|spec| spec.definition_body)
            .is_none_or(|grammar| grammar.family != tcl_registry::definer::DefinerFamily::TclOo)
            || class.superclasses.iter().any(|parent| {
                super::class_hierarchy::resolve_class_name(
                    parent,
                    &class.qualified_name,
                    |candidate| result.all_classes.contains_key(candidate),
                    tails,
                )
                .is_none()
                    && !registry
                        .get(parent)
                        .is_some_and(|spec| spec.traits.contains(Traits::OBJECT_COMMAND_SURFACE))
            })
    })
}
