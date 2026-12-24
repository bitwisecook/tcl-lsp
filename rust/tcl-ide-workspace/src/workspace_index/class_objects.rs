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

//! Classes whose own object may answer a manufacturer word (`Kid new`) before
//! the class system does, so that the call need not make a `Kid`.

use std::collections::{HashMap, HashSet};

use tcl_ide_names::receiver_identity::ReplacedManufacturers;
use tcl_syntax::naming;

use super::{WorkspaceClass, WorkspaceIndex};

impl WorkspaceIndex {
    /// The classes that replace or hide a manufacturer word: by a class-side
    /// member or `unexport`, by `oo::objdefine CLS method`, or by a method of
    /// their metaclass. A class-side mixin or filter, or one in the metaclass
    /// chain, may answer any word.
    #[must_use]
    pub fn replaced_manufacturers(
        &self,
        is_manufacturer: impl Fn(&str) -> bool,
    ) -> ReplacedManufacturers {
        let mut records: HashMap<&str, Vec<&WorkspaceClass>> = HashMap::new();
        for class in self.classes() {
            records
                .entry(class.qualified_name.as_str())
                .or_default()
                .push(class);
        }
        let named = |name: &str| records.get(name).map_or(&[][..], Vec::as_slice);
        let words_of = |names: &mut dyn Iterator<Item = &str>| -> Vec<String> {
            names
                .filter(|name| is_manufacturer(name))
                .map(str::to_owned)
                .collect()
        };
        let mut inherited: HashSet<&str> = HashSet::new();
        let mut out = ReplacedManufacturers::default();
        for class in self.classes() {
            let owner = class.qualified_name.as_str();
            if !class.class_object_interceptors.is_empty() {
                out.replace_all(owner);
            }
            let mut own = class
                .methods
                .iter()
                .filter(|method| class.class_method(&method.name) == Some(*method))
                .map(|method| method.name.as_str())
                .chain(class.object_methods.iter().map(String::as_str));
            for word in words_of(&mut own) {
                out.replace(owner, &word);
            }
            for word in words_of(&mut class.class_unexports.iter().map(String::as_str)) {
                out.hide(owner, &word);
            }
            if class
                .methods
                .iter()
                .any(|method| !method.is_self_method && is_manufacturer(&method.name))
            {
                inherited.insert(owner);
            }
        }
        for class in self.classes() {
            let owner = class.qualified_name.as_str();
            let metaclass = (!class.via_define)
                .then(|| metaclass_of(class, |name| records.contains_key(name)))
                .flatten();
            if let Some(metaclass) = metaclass {
                for link in self.class_linearisation(&metaclass) {
                    for record in named(&link) {
                        if !record.filters.is_empty() || !record.mixins.is_empty() {
                            out.replace_all(owner);
                        }
                        let mut methods = record
                            .methods
                            .iter()
                            .filter(|method| record.instance_method(&method.name) == Some(*method))
                            .map(|method| method.name.as_str());
                        for word in words_of(&mut methods) {
                            out.replace(owner, &word);
                        }
                    }
                }
            }
            if inherited.is_empty() || class.superclasses.is_empty() {
                continue;
            }
            for link in self.class_linearisation(owner) {
                if link == owner || !inherited.contains(link.as_str()) {
                    continue;
                }
                for record in named(&link) {
                    let mut methods = record
                        .methods
                        .iter()
                        .filter(|method| {
                            !method.is_self_method
                                && record.class_method(&method.name) == Some(*method)
                        })
                        .map(|method| method.name.as_str());
                    for word in words_of(&mut methods) {
                        out.replace(owner, &word);
                    }
                }
            }
        }
        out
    }

    /// The procedures of `procedures` and the classes of `replaced` whose code
    /// cannot return an instance of `family`: their files call no class of the
    /// family, and the files that declare classes run no `next` or `my`.
    #[must_use]
    pub fn commands_unrelated_to(
        &self,
        family: &HashSet<&str>,
        replaced: &ReplacedManufacturers,
        dispatches_on_self: impl Fn(&str) -> bool,
    ) -> HashSet<String> {
        let callers: HashSet<&str> = self
            .invocations()
            .filter(|invocation| {
                invocation.lookup.is_execution_site()
                    && invocation.resolution_candidates.iter().any(|name| {
                        family.contains(naming::unroot_rooted_key(name).unwrap_or(name))
                    })
            })
            .map(|invocation| invocation.uri.as_str())
            .collect();
        let mut related: HashSet<&str> = HashSet::new();
        let mut unrelated: HashSet<String> = HashSet::new();
        for procedure in self.live_procs() {
            let name = procedure.qualified_name.as_str();
            if callers.contains(procedure.uri.as_str()) {
                related.insert(name);
            } else {
                unrelated.insert(name.to_owned());
            }
        }
        unrelated.retain(|name| !related.contains(name.as_str()));
        let class_files: HashSet<&str> = self.classes().map(|class| class.uri.as_str()).collect();
        let closed = class_files.iter().all(|uri| !callers.contains(*uri))
            && !self.invocations().any(|invocation| {
                class_files.contains(invocation.uri.as_str())
                    && dispatches_on_self(&invocation.name)
            });
        if closed {
            unrelated.extend(replaced.classes().cloned());
        }
        unrelated
    }
}

/// The indexed class that made `class`, looked up from the namespace that
/// holds it.
fn metaclass_of(class: &WorkspaceClass, is_class: impl Fn(&str) -> bool) -> Option<String> {
    let (holder, _) = naming::key_holder_and_tail(&class.qualified_name);
    let holder = if holder.is_empty() { "::" } else { holder };
    naming::command_resolution_candidates_from_namespace_keys::<&str>(holder, &[], &class.metaclass)
        .into_iter()
        .find(|name| is_class(name))
}
