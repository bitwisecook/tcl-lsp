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

//! The order in which the implementations of a method are called (C's
//! `tclOOCall.c`): what mixins contribute, at any depth, comes ahead of the
//! rest, and what is reached twice comes as late as it can.

use std::collections::BTreeSet;

use tcl_core_types::OoId;

use super::{CallStep, FilterDeclarer, Interp, OoState, MAX_MRO_DEPTH, MAX_MRO_VISITS};

/// A provider of methods: an identity, and whether as an object, by its own
/// methods, or as a class.
pub(super) type Provider = (OoId, bool);

/// The classes met on a walk up from an object or a class, repeats included.
struct Walk<'a> {
    oo: &'a OoState,
    /// Those reached through a mixin.
    mixed: Vec<OoId>,
    plain: Vec<OoId>,
    /// The classes being walked, which breaks cycles.
    path: Vec<OoId>,
    /// The visits left, see [`MAX_MRO_VISITS`].
    budget: u32,
}

impl<'a> Walk<'a> {
    fn new(oo: &'a OoState) -> Self {
        Self {
            oo,
            mixed: Vec::new(),
            plain: Vec::new(),
            path: Vec::new(),
            budget: MAX_MRO_VISITS,
        }
    }

    /// The mixins of `class`, the class itself, then its superclasses. Past
    /// either limit it goes no further up. Only mixins and several
    /// superclasses take native stack.
    fn linearize_class(&mut self, class: OoId, mixed: bool, depth: u32) {
        let oo = self.oo;
        let above = self.path.len();
        let mut next = Some(class);
        while let Some(class) = next.take() {
            if MAX_MRO_DEPTH.exceeded(depth) || self.budget == 0 || self.path.contains(&class) {
                break;
            }
            self.budget -= 1;
            self.path.push(class);
            let definition = oo.classes.get(&class);
            for &mixin in definition.into_iter().flat_map(|c| &c.mixins) {
                self.linearize_class(mixin, true, depth + 1);
            }
            if mixed {
                self.mixed.push(class);
            } else {
                self.plain.push(class);
            }
            match definition.map_or(&[][..], |c| &c.supers) {
                [only] => next = Some(*only),
                several => {
                    for &superclass in several {
                        self.linearize_class(superclass, mixed, depth + 1);
                    }
                }
            }
        }
        self.path.truncate(above);
    }
}

fn keep_last(providers: impl DoubleEndedIterator<Item = Provider>) -> Vec<Provider> {
    let mut seen = BTreeSet::new();
    let mut kept: Vec<Provider> = providers.rev().filter(|p| seen.insert(*p)).collect();
    kept.reverse();
    kept
}

fn as_class(class: OoId) -> Provider {
    (class, false)
}

impl Interp {
    /// What provides the methods of `object`, in the order they are called.
    pub(super) fn object_providers(&self, object: OoId) -> Vec<Provider> {
        let oo = self.oo.borrow();
        let Some(definition) = oo.objects.get(&object) else {
            return vec![(object, true)];
        };
        let mut walk = Walk::new(&oo);
        for &mixin in &definition.mixins {
            walk.linearize_class(mixin, true, 0);
        }
        walk.linearize_class(definition.class, false, 0);
        let mixed = walk.mixed.into_iter().map(as_class);
        let plain = walk.plain.into_iter().map(as_class);
        keep_last(mixed.chain([(object, true)]).chain(plain))
    }

    /// What provides the methods, constructors and destructors of an instance
    /// of `class`, in the order they are called.
    pub(super) fn class_providers(&self, class: OoId) -> Vec<Provider> {
        let oo = self.oo.borrow();
        let mut walk = Walk::new(&oo);
        walk.linearize_class(class, false, 0);
        keep_last(walk.mixed.into_iter().chain(walk.plain).map(as_class))
    }

    /// Whether instances of `class` have the methods of `ancestor`.
    pub(super) fn class_descends_from(&self, class: OoId, ancestor: OoId) -> bool {
        self.class_providers(class).contains(&as_class(ancestor))
    }

    /// Whether instances of `class` are classes.
    pub(super) fn creates_classes(&self, class: OoId) -> bool {
        let root = self.oo.borrow().class_root;
        root.is_some_and(|root| self.class_descends_from(class, root))
    }

    /// Whether `class`, or one derived from it, is mixed into `object` itself.
    pub(super) fn mixes_in(&self, object: OoId, class: OoId) -> bool {
        let oo = self.oo.borrow();
        let object = oo.objects.get(&object);
        let mut mixins = object.into_iter().flat_map(|o| &o.mixins);
        mixins.any(|&mixin| self.class_descends_from(mixin, class))
    }

    /// The filter steps ahead of a call on `target`, an object or the instances
    /// of a class, whose methods `providers` provide: first those an object's
    /// own mixins declare, then its own, then those of its class. A filter a
    /// class declared is there once by name.
    pub(super) fn active_filters(&self, target: Provider, providers: &[Provider]) -> Vec<CallStep> {
        let oo = self.oo.borrow();
        let object = oo.objects.get(&target.0).filter(|_| target.1);
        let mut mixins = Walk::new(&oo);
        for &mixin in object.into_iter().flat_map(|o| &o.mixins) {
            mixins.linearize_class(mixin, true, 0);
        }
        let mut class = Walk::new(&oo);
        class.linearize_class(object.map_or(target.0, |o| o.class), false, 0);
        let own = object.into_iter().flat_map(|o| &o.filters);

        let mut done = BTreeSet::new();
        let mut steps = Vec::new();
        for entity in mixins.mixed {
            self.add_class_filters(&oo, entity, providers, &mut done, &mut steps);
        }
        for name in own {
            self.add_filter(providers, name, target, &mut steps);
        }
        for entity in class.mixed.into_iter().chain(class.plain) {
            self.add_class_filters(&oo, entity, providers, &mut done, &mut steps);
        }
        steps
    }

    fn add_class_filters<'a>(
        &self,
        oo: &'a OoState,
        entity: OoId,
        providers: &[Provider],
        done: &mut BTreeSet<&'a [u8]>,
        steps: &mut Vec<CallStep>,
    ) {
        let class = oo.classes.get(&entity);
        for name in class.into_iter().flat_map(|c| &c.filters) {
            if done.insert(name) {
                self.add_filter(providers, name, as_class(entity), steps);
            }
        }
    }

    /// Add the implementations of the filter `name`. One that is there already
    /// moves to the end and keeps its declarer.
    fn add_filter(
        &self,
        providers: &[Provider],
        name: &[u8],
        (entity, is_object): Provider,
        steps: &mut Vec<CallStep>,
    ) {
        for mut step in self.method_steps(providers, name) {
            let same = |known: &CallStep| {
                (known.provider, known.is_object) == (step.provider, step.is_object)
                    && known.method == step.method
            };
            if let Some(position) = steps.iter().position(same) {
                step = steps.remove(position);
            } else {
                step.filter = Some(FilterDeclarer { entity, is_object });
            }
            steps.push(step);
        }
    }
}
