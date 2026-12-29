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

//! Receivers known by declaration when the command table issues no receipt.
//!
//! A class body the table cannot close (a `self method`, a mixin, a
//! `private` member) leaves every later use of the class unproved, though
//! the document says plainly which class it is. These answers are weaker
//! than a receipt, so any other claim on the name abstains.

use crate::analyser::state::Analyser;
use rustc_hash::FxHashMap;
use tcl_registry::definer::DefinerFamily;
use tcl_registry::{ObjectDispatchLayer, ObjectDispatchTransition, StateTransition};

/// Where this document calls the `TclOO` classes it declares.
#[derive(Default)]
pub(super) struct DeclaredClasses {
    called_at: FxHashMap<u32, String>,
    destroyed_at: FxHashMap<String, u32>,
    /// Some configuration reaches objects by more than their written class:
    /// the root class is redefined, or a class body reconfigures an object it
    /// computes, as `oo::objdefine [self] class B` does.
    open: bool,
}

impl DeclaredClasses {
    /// The class the command written at `off` names.
    pub(super) fn called_at(&self, off: u32) -> Option<&str> {
        self.called_at.get(&off).map(String::as_str)
    }
}

impl Analyser {
    pub(super) fn declared_classes(&self) -> DeclaredClasses {
        let mut declared = DeclaredClasses::default();
        if self.result.all_classes.is_empty() {
            return declared;
        }
        for invocation in &self.result.command_invocations {
            declared.open |= self.configures_beyond_its_class(invocation);
            let Some(class_q) = invocation
                .resolved_qualified_name
                .as_ref()
                .filter(|name| self.result.all_classes.contains_key(*name))
                .or_else(|| self.foreign_class_called(invocation))
            else {
                continue;
            };
            let off = invocation.range.start();
            let destroys = self
                .head_identities
                .invocation_at_source("", off)
                .original_recorded_command()
                .is_some_and(|(command, _)| {
                    command.texts.get(1).is_some_and(|method| {
                        self.registry
                            .as_deref()
                            .is_some_and(|registry| registry.is_destructive_object_method(method))
                    })
                });
            if destroys {
                declared
                    .destroyed_at
                    .entry(class_q.clone())
                    .and_modify(|first| *first = off.min(*first))
                    .or_insert(off);
            }
            declared.called_at.insert(off, class_q.clone());
        }
        declared
    }

    /// The class of another document that a call no command here answers
    /// names, searched in the order Tcl looks the word up.
    fn foreign_class_called<'a>(
        &self,
        invocation: &'a tcl_binding::signature_scan::types::SignatureCommandInvocation,
    ) -> Option<&'a String> {
        let foreign = self.workspace_class_defs.as_ref()?;
        if invocation.resolved_command_reference.is_some() {
            return None;
        }
        invocation
            .resolution_candidates
            .iter()
            .take_while(|name| !self.command_name_disturbed(name) && !self.may_import(name))
            .find(|name| foreign.contains_key(*name) && self.result.all_classes.contains_key(*name))
    }

    /// Whether a `namespace import` here may put a command at `name`.
    fn may_import(&self, name: &str) -> bool {
        let (_, tail) = tcl_syntax::naming::key_holder_and_tail(name);
        self.result.namespace_imports.iter().any(|import| {
            tcl_syntax::naming::qualify(&import.ns, tail) == name
                && import
                    .source
                    .as_ref()
                    .is_none_or(|source| tcl_syntax::glob::string_match(&source.tail_pattern, tail))
        })
    }

    fn configures_beyond_its_class(
        &self,
        invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
    ) -> bool {
        let off = invocation.range.start();
        self.configured_objects(invocation)
            .iter()
            .any(|(layer, target)| match layer {
                ObjectDispatchLayer::Object => {
                    target.starts_with(['$', '['])
                        && self.result.all_classes.values().any(|class| {
                            class.body_span.start() <= off && off < class.body_span.end()
                        })
                }
                ObjectDispatchLayer::Class => super::method_resolution::OO_BASE
                    .contains(&tcl_syntax::naming::normalise_qualified_name(target).as_str()),
            })
    }

    /// Whether this document may add a method to an object or class that a
    /// package defines: `oo::objdefine $o …`, `oo::define ::pkg::Class …`.
    pub(in crate::analyser::diagnostics) fn extends_package_objects(&self) -> bool {
        self.result.command_invocations.iter().any(|invocation| {
            self.configured_objects(invocation)
                .iter()
                .any(|(layer, target)| match layer {
                    ObjectDispatchLayer::Object => true,
                    ObjectDispatchLayer::Class => !self
                        .result
                        .all_classes
                        .contains_key(&tcl_syntax::naming::normalise_qualified_name(target)),
                })
        })
    }

    /// The objects and classes a definition command written here changes, as
    /// it spells them.
    fn configured_objects(
        &self,
        invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
    ) -> Vec<(ObjectDispatchLayer, String)> {
        let Some(registry) = self.registry.as_deref().filter(|registry| {
            registry
                .get(&invocation.name)
                .is_some_and(|spec| spec.definition_body.is_some())
        }) else {
            return Vec::new();
        };
        let Some((command, _)) = self
            .head_identities
            .invocation_at_source("", invocation.range.start())
            .original_recorded_command()
        else {
            return Vec::new();
        };
        let words: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
        let Some(resolved) = registry.resolve_invocation(&invocation.name, &words, None) else {
            return Vec::new();
        };
        resolved
            .state_transitions()
            .facts()
            .iter()
            .filter_map(|fact| {
                let StateTransition::ObjectDispatch(ObjectDispatchTransition::Configure {
                    target,
                    layer,
                }) = &fact.transition
                else {
                    return None;
                };
                let target = target.argument_index().and_then(|at| words.get(at))?;
                Some((*layer, (*target).to_owned()))
            })
            .collect()
    }

    /// `class_q` when it is a `TclOO` class this document declares before
    /// `off` (or `off` runs later, inside a body) and nothing in the
    /// document rebinds the name or has destroyed the class by then.
    pub(super) fn declared_class_at(
        &self,
        declared: &DeclaredClasses,
        class_q: &str,
        off: u32,
    ) -> Option<&str> {
        if declared.open {
            return None;
        }
        let (class_q, class) = self.result.all_classes.get_key_value(class_q)?;
        let in_body = self.result.offset_is_inside_any_definition_body(off);
        ((in_body || class.name_span.start() < off)
            && declared
                .destroyed_at
                .get(class_q)
                .is_none_or(|destroyed| !in_body && off < *destroyed)
            && self
                .class_definer_grammar(class_q)
                .is_some_and(|grammar| grammar.family == DefinerFamily::TclOo)
            && !self.command_name_disturbed(class_q)
            && !self.site_in_child_interp(off))
        .then_some(class_q)
    }

    /// Whether this document renames, aliases, deletes or defines a proc
    /// over the command `name` anywhere.
    pub(in crate::analyser) fn command_name_disturbed(&self, name: &str) -> bool {
        let bare = tcl_syntax::naming::without_leading_colons(name);
        let qualified = tcl_syntax::naming::normalise_qualified_name(name);
        [bare, qualified.as_str()].iter().any(|name| {
            self.command_aliases.contains_key(*name)
                || self.renamed_commands.contains_key(*name)
                || self.renamed_commands.values().any(|old| old == *name)
                || self.deleted_commands.contains_key(*name)
                || self.result.all_procs.contains_key(*name)
        })
    }
}
