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

use super::state::{Analyser, InterpreterExecution};
use super::types::{AnalysisResult, ClassDef};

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
        for teardown in std::mem::take(&mut self.object_teardowns) {
            if self
                .result
                .offset_is_inside_any_definition_body(teardown.offset)
            {
                continue;
            }
            for name in self.torn_down_commands(&teardown) {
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
        let answers = |class: &ClassDef, class_side: bool| {
            registry.object_command_destructors().any(|method| {
                if class_side {
                    result.class_object_may_answer(class, method.name)
                } else {
                    chain_may_answer(result, class, method.name)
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

    fn torn_down_commands(&self, teardown: &ObjectTeardown) -> Vec<String> {
        let at = teardown.offset;
        let Some(registry) = self.registry.as_deref() else {
            return Vec::new();
        };
        let result = &self.result;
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
                    result
                        .all_classes
                        .values()
                        .filter(|other| {
                            other.name_span.start() < at
                                && (other.qualified_name == name
                                    || result.class_chain_any(other, |base, _| {
                                        base.qualified_name == name
                                    }))
                        })
                        .map(|other| other.qualified_name.clone())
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
                            !chain_may_answer(result, class, &teardown.method)
                                && !chain_is_open(result, registry, class)
                        });
                return if inherited { vec![name] } else { Vec::new() };
            }
        }
        Vec::new()
    }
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
fn chain_may_answer(result: &AnalysisResult, class: &ClassDef, word: &str) -> bool {
    result.class_chain_any(class, |class, _| {
        class.methods.contains_key(word)
            || class.unexports.contains(word)
            || !class.filters.is_empty()
            || !class.mixins.is_empty()
    })
}

/// Whether the chain holds a class this document cannot see.
fn chain_is_open(
    result: &AnalysisResult,
    registry: &tcl_registry::CommandRegistry,
    class: &ClassDef,
) -> bool {
    let tails = super::class_hierarchy::build_tail_index(result.all_classes.keys());
    result.class_chain_any(class, |class, _| {
        registry
            .get(&class.metaclass)
            .and_then(|spec| spec.definition_body)
            .is_none_or(|grammar| grammar.family != tcl_registry::definer::DefinerFamily::TclOo)
            || class.superclasses.iter().any(|parent| {
                super::class_hierarchy::resolve_class_name(
                    parent,
                    &class.qualified_name,
                    |candidate| result.all_classes.contains_key(candidate),
                    &tails,
                )
                .is_none()
                    && !registry.get(parent).is_some_and(|spec| {
                        spec.traits
                            .contains(tcl_registry::Traits::OBJECT_COMMAND_SURFACE)
                    })
            })
    })
}
