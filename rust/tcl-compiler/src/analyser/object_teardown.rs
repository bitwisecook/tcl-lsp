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

use tcl_registry::{CommandRegistry, Traits};

use super::state::{Analyser, InterpreterExecution};
use super::types::{AnalysisResult, ClassDef};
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
        if self.interpreter_execution != InterpreterExecution::Definite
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
        for teardown in teardowns {
            if self
                .result
                .offset_is_inside_any_definition_body(teardown.offset)
            {
                continue;
            }
            for name in self.torn_down_commands(&teardown, &family) {
                self.result
                    .destroyed_commands
                    .insert(name.clone(), teardown.offset);
                self.record_command_deletion(name, teardown.offset);
            }
        }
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

    fn torn_down_commands(&self, teardown: &ObjectTeardown, family: &ClassFamily) -> Vec<String> {
        let at = teardown.offset;
        let Some(registry) = self.registry.as_deref() else {
            return Vec::new();
        };
        let result = &self.result;
        if root_class_may_answer(result, registry, &teardown.method) {
            return Vec::new();
        }
        let path = result
            .namespace_paths
            .get(&teardown.namespace)
            .map_or(&[][..], Vec::as_slice);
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
        let calls = || {
            result.command_invocations.iter().filter(|call| {
                call.callback_arity.is_none() && !call.existence_probe && !call.is_mathfunc_call
            })
        };
        let bindings: HashSet<u32> = result
            .instance_command_bindings
            .iter()
            .map(|binding| binding.creation_offset)
            .collect();
        let mut sites = Vec::new();
        let mut local_calls = Vec::new();
        let mut bodies_create = false;
        for call in calls() {
            let at = call.range.start();
            let in_body = super::scope::innermost_scope_is_callable(&result.global_scope, at);
            if !in_body && result.offset_is_inside_any_definition_body(at) {
                // A word of a class definition script, such as `superclass`.
                continue;
            }
            if in_body && bodies_create {
                continue;
            }
            match self.creation_by(registry, call) {
                Creation::Never => {}
                Creation::Possible if in_body => bodies_create = true,
                Creation::Possible if bindings.contains(&at) => {}
                Creation::Possible => sites.push(at),
                Creation::ByDefinitions if in_body => {}
                Creation::ByDefinitions => local_calls.push(at),
            }
        }
        if bodies_create {
            sites.append(&mut local_calls);
        }
        sites.sort_unstable();
        sites
    }

    fn creation_by(
        &self,
        registry: &CommandRegistry,
        call: &SignatureCommandInvocation,
    ) -> Creation {
        let result = &self.result;
        let names = |table: &dyn Fn(&str) -> bool| {
            call.resolved_qualified_name.as_deref().is_some_and(table)
                || call.resolution_candidates.iter().any(|name| table(name))
                || table(&crate::naming::normalise_qualified_name(&call.name))
        };
        let dynamic = crate::naming::is_dynamic_word(&call.name);
        if !dynamic && names(&|name| result.all_procs.contains_key(name)) {
            return Creation::ByDefinitions;
        }
        let is_object = dynamic
            || names(&|name| result.all_classes.contains_key(name))
            || result.created_instance_commands.contains(&call.name);
        if is_object {
            let word = call
                .subcommand_word
                .and_then(|span| self.source.get(span.start() as usize..span.end() as usize));
            let names_its_product = word.is_none_or(|word| {
                registry
                    .manufacturer_methods(word)
                    .any(|method| method.names_instance_at.is_some())
            });
            return if names_its_product {
                Creation::Possible
            } else {
                Creation::ByDefinitions
            };
        }
        match registry.get(&call.name) {
            Some(spec)
                if spec.defines_command_at.is_some()
                    || spec.traits.intersects(
                        Traits::DYNAMIC_EVAL_BODY.union(Traits::LOADS_EXTERNAL_UNIT),
                    ) =>
            {
                Creation::Possible
            }
            Some(_) => Creation::Never,
            None => Creation::Possible,
        }
    }
}

/// What a call can do to a command name the walk records no creation of.
enum Creation {
    Never,
    /// Only what the document's own procedures and methods do.
    ByDefinitions,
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
