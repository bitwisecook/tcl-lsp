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

//! Which implementations a method call runs, and which methods a caller sees.
//!
//! These are the walks of `tclOOCall.c`. Each path from an object up to
//! `oo::object` decides for itself whether the method is exported, by the first
//! class on it that says anything of the name, so no single precedence list
//! answers the question.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use tcl_runtime_api::OoId;

use super::{
    CLASS_METHODS, FilterPass, FilterTag, Method, OBJECT_METHODS, OoState, Step, exported_builtin,
};

/// Who may call a method.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    /// Everyone.
    Public,
    /// The object itself, through `my`.
    Unexported,
    /// Methods of the class or object that declares it (TIP 500).
    Private,
}

/// What a class or object says of a method name: its export state, and whether
/// it implements the method or only exports or hides an inherited one.
#[derive(Clone, Copy)]
struct Record {
    scope: Scope,
    implemented: bool,
}

/// What a call is made on: an object, or a class standing for its instances.
#[derive(Clone, Copy)]
pub(super) enum Subject {
    Object(OoId),
    Instance(OoId),
}

/// The method that makes a call, by what declares it.
#[derive(Clone, Copy, Default)]
pub(super) struct Caller {
    pub(super) object: Option<OoId>,
    pub(super) class: Option<OoId>,
}

/// The state of a walk. It is made twice, first for what mixins contribute.
#[derive(Clone, Copy)]
struct Walk {
    building_mixins: bool,
    via_mixin: bool,
    /// The path has a record that decided the export state.
    decided: bool,
}

struct Chain<'a> {
    oo: &'a OoState,
    name: &'a str,
    public: bool,
    caller: Caller,
    filter: Option<Rc<FilterTag>>,
    /// The classes on the current path, as a mixin may lead back to one.
    path: Vec<OoId>,
    steps: Vec<Step>,
}

impl Chain<'_> {
    fn build(&mut self, subject: Subject) {
        for building_mixins in [true, false] {
            let walk = Walk {
                building_mixins,
                via_mixin: false,
                decided: false,
            };
            match subject {
                Subject::Object(object) => self.object(object, walk),
                Subject::Instance(class) => self.class_side(class, walk),
            }
        }
    }

    /// `AddSimpleChainToCallContext`.
    fn object(&mut self, id: OoId, mut walk: Walk) {
        let Some(object) = self.oo.objects.get(&id) else {
            return;
        };
        let own = Step::new(id, true);
        let record = self.oo.record(&own, self.name);
        let record = record.filter(|record| record.scope != Scope::Private);
        let blocked = self.public && record.is_some_and(|record| record.scope != Scope::Public);
        walk.decided |= record.is_some() && !blocked;
        let mixins = Walk {
            via_mixin: true,
            ..walk
        };
        for mixin in &object.mixins {
            self.class_side(*mixin, mixins);
        }
        if !blocked && record.is_some_and(|record| record.implemented) {
            self.add(&own, walk);
        }
        self.privates(object.class, walk);
        if !blocked {
            self.class(object.class, walk);
        }
    }

    fn class_side(&mut self, class: OoId, walk: Walk) {
        self.privates(class, walk);
        self.class(class, walk);
    }

    /// `AddSimpleClassChainToCallContext`.
    fn class(&mut self, id: OoId, mut walk: Walk) {
        let Some(class) = self.oo.classes.get(&id) else {
            return;
        };
        if self.path.contains(&id) {
            return;
        }
        self.path.push(id);
        for mixin in &class.mixins {
            let mixins = Walk {
                via_mixin: true,
                ..walk
            };
            self.class(*mixin, mixins);
        }
        let own = Step::new(id, false);
        let record = self.oo.record(&own, self.name);
        let record = record.filter(|record| record.scope != Scope::Private);
        let hidden = record.is_some_and(|record| record.scope != Scope::Public);
        if walk.decided || !self.public || !hidden {
            walk.decided |= record.is_some();
            if record.is_some_and(|record| record.implemented) {
                self.add(&own, walk);
            }
            for above in self.oo.superclasses(id) {
                self.class(above, walk);
            }
        }
        self.path.pop();
    }

    /// `AddPrivatesFromClassChainToCallContext`: the private method of the
    /// caller's class, where the object has that class.
    fn privates(&mut self, id: OoId, walk: Walk) -> bool {
        let Some(caller) = self.caller.class else {
            return false;
        };
        let Some(class) = self.oo.classes.get(&id) else {
            return false;
        };
        if self.path.contains(&id) {
            return false;
        }
        self.path.push(id);
        let mixins = Walk {
            via_mixin: true,
            ..walk
        };
        let mut found = class
            .mixins
            .iter()
            .any(|mixin| self.privates(*mixin, mixins));
        if !found && id == caller {
            let own = Step::new(id, false);
            let record = self.oo.record(&own, self.name);
            found = record.is_some_and(|record| record.scope == Scope::Private);
            if found {
                self.add(&own, walk);
            }
        }
        let found = found
            || self
                .oo
                .superclasses(id)
                .into_iter()
                .any(|above| self.privates(above, walk));
        self.path.pop();
        found
    }

    /// `AddMethodToCallChain`: a method comes as late in the chain as possible.
    fn add(&mut self, step: &Step, walk: Walk) {
        if walk.building_mixins != walk.via_mixin {
            return;
        }
        let known = self.steps.iter().position(|known| {
            known.provider == step.provider
                && known.is_object == step.is_object
                && known.method_name(self.name) == self.name
        });
        let step = match known {
            Some(at) => self.steps.remove(at),
            None => Step {
                filter: self.filter.clone(),
                ..step.clone()
            },
        };
        self.steps.push(step);
    }
}

impl OoState {
    fn methods_of(&self, step: &Step) -> Option<&BTreeMap<String, Method>> {
        if step.is_object {
            self.objects.get(&step.provider).map(|o| &o.methods)
        } else {
            self.classes.get(&step.provider).map(|c| &c.methods)
        }
    }

    /// The names `step` exports and those it hides without a method of its own.
    fn exports_of(&self, step: &Step) -> Option<(&BTreeSet<String>, &BTreeSet<String>)> {
        if step.is_object {
            let object = self.objects.get(&step.provider)?;
            Some((&object.exported, &object.unexported))
        } else {
            let class = self.classes.get(&step.provider)?;
            Some((&class.exported, &class.unexported))
        }
    }

    fn record(&self, step: &Step, name: &str) -> Option<Record> {
        if let Some(method) = self.methods_of(step)?.get(name) {
            return Some(Record {
                scope: method.scope(),
                implemented: true,
            });
        }
        let (exported, unexported) = self.exports_of(step)?;
        let implemented = self.is_terminus(step, name);
        let scope = if unexported.contains(name) {
            Scope::Unexported
        } else if exported.contains(name) || (implemented && exported_builtin(name)) {
            Scope::Public
        } else if implemented {
            Scope::Unexported
        } else {
            return None;
        };
        Some(Record { scope, implemented })
    }

    /// The `unknown` methods that a call naming no method of `subject` runs.
    pub(super) fn unknown_chain(&self, subject: Subject) -> Vec<Step> {
        let mut chain = self.call_chain(subject, "unknown", false, Caller::default());
        for step in &mut chain {
            step.missed = true;
        }
        chain
    }

    /// The implementations of `name` that a call on `subject` runs, most
    /// specific first, without filters. A `public` call finds exported ones,
    /// and `caller` those private to it.
    pub(super) fn call_chain(
        &self,
        subject: Subject,
        name: &str,
        public: bool,
        caller: Caller,
    ) -> Vec<Step> {
        let mut chain = Chain {
            oo: self,
            name,
            public,
            caller,
            filter: None,
            path: Vec::new(),
            steps: Vec::new(),
        };
        if let Subject::Object(object) = subject
            && caller.object == Some(object)
        {
            let own = Step::new(object, true);
            let record = self.record(&own, name);
            if record.is_some_and(|record| record.scope == Scope::Private) {
                chain.steps.push(own);
            }
        }
        chain.build(subject);
        chain.steps
    }

    /// `chain` behind the filters of `subject`, or, while one of its filters
    /// runs, marked so that the whole chain stays unfiltered.
    pub(super) fn with_filters(
        &self,
        subject: Subject,
        caller: Caller,
        chain: Vec<Step>,
    ) -> Vec<Step> {
        let mut names: Vec<(String, OoId, bool)> = Vec::new();
        let mut seen = BTreeSet::new();
        let class = match subject {
            Subject::Instance(class) => class,
            Subject::Object(id) => {
                let Some(object) = self.objects.get(&id) else {
                    return chain;
                };
                if object.filter_handling {
                    let unfiltered = chain.into_iter().map(|step| Step {
                        under_filter: true,
                        ..step
                    });
                    return unfiltered.collect();
                }
                for mixin in &object.mixins {
                    self.class_filters(*mixin, FilterPass::Any, true, &mut names, &mut seen);
                }
                for filter in &object.filters {
                    if !names.iter().any(|(name, ..)| name == filter) {
                        names.push((filter.clone(), id, true));
                    }
                }
                object.class
            }
        };
        for pass in [FilterPass::Mixins, FilterPass::Plain] {
            seen.clear();
            self.class_filters(class, pass, false, &mut names, &mut seen);
        }
        if names.is_empty() {
            return chain;
        }
        let mut full = Vec::new();
        for (name, declarer, declarer_is_object) in names {
            let mut filters = Chain {
                oo: self,
                name: &name,
                public: false,
                caller: Caller {
                    object: None,
                    class: if declarer_is_object {
                        caller.class
                    } else {
                        Some(declarer)
                    },
                },
                filter: Some(Rc::new(FilterTag {
                    name: name.clone(),
                    declarer,
                    declarer_is_object,
                })),
                path: Vec::new(),
                steps: Vec::new(),
            };
            filters.build(subject);
            full.append(&mut filters.steps);
        }
        full.extend(chain);
        full
    }

    /// `TclOOGetSortedMethodList`: the methods that a `public` call on
    /// `subject` may name, or all but the private ones of others.
    pub(super) fn method_names(
        &self,
        subject: Subject,
        public: bool,
        caller: Caller,
    ) -> BTreeSet<String> {
        let mut names = Names {
            oo: self,
            public,
            seen: BTreeSet::new(),
            found: BTreeMap::new(),
        };
        let (class, mixins) = match subject {
            Subject::Instance(class) => (class, &[][..]),
            Subject::Object(id) => {
                let Some(object) = self.objects.get(&id) else {
                    return BTreeSet::new();
                };
                names.add_all(&Step::new(id, true), |_| true);
                names.add_all(&Step::new(object.class, false), |scope| {
                    scope == Scope::Unexported
                });
                (object.class, &object.mixins[..])
            }
        };
        let callers = [
            caller.object.map(|id| Step::new(id, true)),
            caller.class.map(|id| Step::new(id, false)),
        ];
        for step in callers.iter().flatten() {
            for name in self.names_in_scope(step, Scope::Private) {
                let found = Found {
                    listed: true,
                    implemented: true,
                };
                names.found.insert(name, found);
            }
        }
        names.class(class);
        for mixin in mixins {
            names.class(*mixin);
        }
        let found = names.found.into_iter();
        found
            .filter(|(_, found)| found.listed && found.implemented)
            .map(|(name, _)| name)
            .collect()
    }

    /// The methods of `scope` that `step` implements itself.
    pub(super) fn names_in_scope(&self, step: &Step, scope: Scope) -> BTreeSet<String> {
        let mut names = self.recorded_names(step);
        names.retain(|name| {
            self.record(step, name)
                .is_some_and(|record| record.implemented && record.scope == scope)
        });
        names
    }

    /// The names `step` has a record of.
    fn recorded_names(&self, step: &Step) -> BTreeSet<String> {
        let builtin: &[&str] = match Some(step.provider) {
            _ if step.is_object => &[],
            root if root == self.object_root => OBJECT_METHODS,
            root if root == self.class_root => CLASS_METHODS,
            _ => &[],
        };
        let methods = self.methods_of(step).into_iter().flat_map(BTreeMap::keys);
        let exports = self.exports_of(step).into_iter();
        methods
            .chain(exports.flat_map(|(exported, unexported)| exported.iter().chain(unexported)))
            .cloned()
            .chain(builtin.iter().map(|name| (*name).to_owned()))
            .collect()
    }
}

/// A method list under construction. The first record of a name decides whether
/// it is listed.
struct Names<'a> {
    oo: &'a OoState,
    public: bool,
    seen: BTreeSet<OoId>,
    found: BTreeMap<String, Found>,
}

struct Found {
    listed: bool,
    implemented: bool,
}

impl Names<'_> {
    /// `AddClassMethodNames`.
    fn class(&mut self, id: OoId) {
        let Some(class) = self.oo.classes.get(&id) else {
            return;
        };
        if !self.seen.insert(id) {
            return;
        }
        for mixin in &class.mixins {
            self.class(*mixin);
        }
        self.add_all(&Step::new(id, false), |_| true);
        for above in self.oo.superclasses(id) {
            self.class(above);
        }
    }

    fn add_all(&mut self, step: &Step, wanted: impl Fn(Scope) -> bool) {
        for name in self.oo.recorded_names(step) {
            let Some(record) = self.oo.record(step, &name) else {
                continue;
            };
            if record.scope == Scope::Private || !wanted(record.scope) {
                continue;
            }
            let listed = !self.public || record.scope == Scope::Public;
            self.found
                .entry(name)
                .and_modify(|found| found.implemented |= record.implemented)
                .or_insert(Found {
                    listed,
                    implemented: record.implemented,
                });
        }
    }
}
