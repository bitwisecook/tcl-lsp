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

//! What the read part of a script has left behind under each name.

use std::collections::HashMap;

use tcl_registry::ObjectDispatchTarget;

/// What a command name stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entity {
    Class,
    Object,
    /// An object that may be a class, since its class is not known in full.
    Either,
    Procedure,
}

/// The relations of a class, by the qualified names of the other classes.
#[derive(Clone, Default)]
pub(super) struct Relations {
    pub(super) superclasses: Vec<String>,
    pub(super) mixins: Vec<String>,
}

/// The names that the commands read so far surely left in place.
#[derive(Clone, Default)]
pub(super) struct Names {
    entities: HashMap<String, Entity>,
    /// The metaclass word each class was made with.
    metaclasses: HashMap<String, String>,
    relations: HashMap<String, Relations>,
    /// Variables that hold an object, and whether it is destroyed.
    holders: HashMap<String, bool>,
}

impl Names {
    pub(super) fn forget_all(&mut self) {
        *self = Self::default();
    }

    /// The qualified name `written` has in `namespace`: the known global one
    /// where the namespace holds none.
    pub(super) fn key(&self, namespace: &str, written: &str) -> String {
        let local = tcl_syntax::naming::qualify(namespace, written);
        let global = tcl_syntax::naming::qualify("::", written);
        if !self.entities.contains_key(&local) && self.entities.contains_key(&global) {
            global
        } else {
            local
        }
    }

    pub(super) fn holds(&self, key: &str) -> bool {
        self.entities.contains_key(key)
    }

    pub(super) fn entity(&self, key: &str) -> Option<Entity> {
        self.entities.get(key).copied()
    }

    pub(super) fn find(&self, namespace: &str, written: &str) -> Option<Entity> {
        self.entity(&self.key(namespace, written))
    }

    pub(super) fn enter(&mut self, key: &str, entity: Entity) {
        self.entities.insert(key.to_owned(), entity);
        self.metaclasses.remove(key);
        self.relations.remove(key);
    }

    pub(super) fn enter_class(&mut self, key: &str, metaclass: &str) {
        self.enter(key, Entity::Class);
        self.metaclasses
            .insert(key.to_owned(), metaclass.to_owned());
        self.relations.insert(key.to_owned(), Relations::default());
    }

    pub(super) fn forget_metaclass(&mut self, key: &str) {
        self.metaclasses.remove(key);
    }

    /// Whether the instances of `class` are surely plain objects.
    pub(super) fn makes_plain_objects(&self, class: &str) -> bool {
        self.relations.get(class).is_some_and(|relations| {
            relations
                .superclasses
                .iter()
                .chain(&relations.mixins)
                .all(|parent| {
                    self.relations.contains_key(parent) && self.makes_plain_objects(parent)
                })
        })
    }

    pub(super) fn metaclass(&self, key: &str) -> Option<&str> {
        self.metaclasses.get(key).map(String::as_str)
    }

    /// The known relations of a class. A class whose definition could not be
    /// read in full has none.
    pub(super) fn relations(&mut self, key: &str) -> Option<&mut Relations> {
        self.relations.get_mut(key)
    }

    pub(super) fn forget_relations(&mut self, key: &str) {
        self.relations.remove(key);
    }

    /// Whether `from` is `target` or inherits from it.
    pub(super) fn reaches(&self, from: &str, target: &str) -> bool {
        let mut pending = vec![from];
        let mut seen: Vec<&str> = Vec::new();
        while let Some(class) = pending.pop() {
            if class == target {
                return true;
            }
            if seen.contains(&class) {
                continue;
            }
            seen.push(class);
            if let Some(relations) = self.relations.get(class) {
                pending.extend(
                    relations
                        .superclasses
                        .iter()
                        .chain(&relations.mixins)
                        .map(String::as_str),
                );
            }
        }
        false
    }

    /// An object is gone. Its class, its parts and its instances may go too.
    pub(super) fn destroy(&mut self) {
        let holders = std::mem::take(&mut self.holders);
        self.forget_all();
        self.holders = holders;
    }

    pub(super) fn copied(&mut self, target: &ObjectDispatchTarget) {
        if let ObjectDispatchTarget::Named(subject) = target {
            match subject.literal() {
                Some(name) => {
                    let key = tcl_syntax::naming::qualify("::", name);
                    self.entities.remove(&key);
                    self.relations.remove(&key);
                }
                None => self.forget_all(),
            }
        }
    }

    pub(super) fn hold(&mut self, variable: &str) {
        self.holders.insert(variable.to_owned(), false);
    }

    /// Whether `variable` holds an object, and then whether it is destroyed.
    pub(super) fn held(&self, variable: &str) -> Option<bool> {
        self.holders.get(variable).copied()
    }

    pub(super) fn destroy_held(&mut self, variable: &str) {
        self.destroy();
        // Destroying one object can destroy those that others hold.
        self.holders.retain(|name, gone| *gone || name == variable);
        self.holders.insert(variable.to_owned(), true);
    }

    pub(super) fn release(&mut self, mentions: impl Fn(&str) -> bool) {
        self.holders.retain(|variable, _| !mentions(variable));
    }
}
