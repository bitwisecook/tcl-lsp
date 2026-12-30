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

use std::collections::{BTreeSet, HashMap, HashSet};

use tcl_ide_names::receiver_identity::{MadeInstances, ReplacedManufacturers, WorkspaceCommands};
use tcl_syntax::naming;

use super::{WorkspaceClass, WorkspaceIndex};

impl WorkspaceIndex {
    /// The commands the workspace's files create.
    #[must_use]
    pub fn commands(&self, registry: tcl_registry::facts::FactView<'_>) -> WorkspaceCommands {
        WorkspaceCommands {
            classes: self.all_class_qnames(),
            procedures: self
                .live_procs()
                .map(|procedure| procedure.qualified_name.clone())
                .collect(),
            exported: self.exported_classes(),
            methods: self
                .classes()
                .flat_map(|class| {
                    let members = class.methods.iter().map(|method| &method.name);
                    members.chain(&class.object_methods).cloned()
                })
                .collect(),
            unrelated: std::collections::HashSet::new(),
            replaced: self.replaced_manufacturers(|word| registry.is_manufacturer_method(word)),
        }
    }

    /// The constructor that an instance of `class` runs, or with `after` the one
    /// that `next` in the constructor of that class runs: its document and name.
    #[must_use]
    pub fn constructor_declaration(
        &self,
        class: &str,
        after: Option<&str>,
    ) -> Option<(String, tcl_lexer::Span)> {
        let mut classes = self.class_linearisation(class);
        if let Some(own) = after {
            let own = classes.iter().position(|class| class == own)?;
            classes.drain(..=own);
        }
        classes
            .iter()
            .flat_map(|class| self.class_records(class))
            .find_map(|record| Some((record.uri.clone(), *record.constructor_spans.last()?)))
    }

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

    /// The files whose bodies decide [`Self::commands_unrelated_to`]: those of
    /// a procedure named like a class, and of every class once some class
    /// replaces a manufacturer word.
    #[must_use]
    pub fn maker_files(&self, replaced: &ReplacedManufacturers) -> BTreeSet<String> {
        let tails: HashSet<&str> = self
            .classes()
            .map(|class| naming::key_holder_and_tail(&class.qualified_name).1)
            .collect();
        let mut files: BTreeSet<String> = self
            .live_procs()
            .filter(|procedure| tails.contains(procedure.name.as_str()))
            .map(|procedure| procedure.uri.clone())
            .collect();
        if replaced.classes().next().is_some() {
            files.extend(self.classes().map(|class| class.uri.clone()));
        }
        files
    }

    /// The procedures, and the classes of `replaced`, whose calls return a new
    /// instance of a class outside `family`. `made` holds what the bodies of
    /// [`Self::maker_files`] make; any other body may hand back an object made
    /// elsewhere.
    #[must_use]
    pub fn commands_unrelated_to(
        &self,
        family: &HashSet<&str>,
        replaced: &ReplacedManufacturers,
        made: &MadeInstances,
        is_manufacturer: impl Fn(&str) -> bool,
    ) -> HashSet<String> {
        let elsewhere = |class: &Option<String>| {
            class.as_deref().is_some_and(|class| {
                !family.contains(naming::unroot_rooted_key(class).unwrap_or(class))
            })
        };
        let every = |bodies: &[(String, Option<String>)], name: &str| {
            let mut bodies = bodies.iter().filter(|(owner, _)| owner == name).peekable();
            bodies.peek().is_some() && bodies.all(|(_, class)| elsewhere(class))
        };
        let mut unrelated: HashSet<String> = self
            .live_procs()
            .map(|procedure| &procedure.qualified_name)
            .filter(|name| every(&made.procedures, name))
            .cloned()
            .collect();
        let tails: HashSet<&str> = self
            .classes()
            .map(|class| naming::key_holder_and_tail(&class.qualified_name).1)
            .collect();
        let interceptors_known = self
            .classes()
            .flat_map(|class| {
                let own = class.class_object_interceptors.iter();
                own.chain(&class.mixins).chain(&class.filters)
            })
            .all(|name| {
                tails.contains(naming::key_holder_and_tail(name).1) || every(&made.methods, name)
            });
        let answers_known = made
            .methods
            .iter()
            // registry-axis-ok: irreducible — TclOO's fallback method, a name the program declares; until never
            .filter(|(name, _)| is_manufacturer(name) || name == "unknown")
            .all(|(_, class)| elsewhere(class));
        if interceptors_known && answers_known {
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
