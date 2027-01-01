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

//! The object a call returns: `[make]`, `[C make]`, `[$o next]`, and a method
//! that returns its own object.
//!
//! A procedure or method returns an object when every value it can return is
//! one. The answer for a method is relative to the object it is called on, so
//! an inherited `return [self]` gives the class of the receiver.

use std::collections::{BTreeSet, HashMap, HashSet};

use tcl_registry::{CommandRegistry, MethodDispatchKind};
use tcl_syntax::naming::command_resolution_candidates;

use super::exits::Exits;
use super::{ObjectHandleFacts, ObjectSet, OwnerIndex, constructor_class, deref_arg_var};
use crate::analyser::class_hierarchy::{ClassHierarchy, MethodBucket};
use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::ir::{MethodKind, Statement, for_each_statement};
use crate::value_shapes::parse_command_substitution_with_config;

/// How deep a value may nest calls and variables before it counts as unknown.
const MAX_VALUE_DEPTH: u8 = 6;

/// What a method returns.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReturnedObject {
    /// An instance of this class.
    Instance(String),
    /// The object that the method was called on: `[self]`.
    Receiver,
    /// A new instance of the class that the method was called on: `[my new]`
    /// in a class method.
    NewInstance,
}

/// The objects a call may return. Empty means not known.
pub type ReturnedObjects = BTreeSet<ReturnedObject>;

/// The classes of the object that calling `method` on `receiver` returns, or
/// an empty set when that is not known.
#[must_use]
pub fn method_result_classes(
    facts: &ObjectHandleFacts,
    hierarchy: &ClassHierarchy,
    (receiver, bucket): (&str, MethodBucket),
    method: &str,
) -> HashSet<String> {
    let Some((provider, _)) = hierarchy.dispatch_provider(receiver, method, true, bucket) else {
        return HashSet::new();
    };
    let Some(returned) = facts.method_returns.get(&format!("{provider}::{method}")) else {
        return HashSet::new();
    };
    let proved =
        |class: &str| (!facts.unproved_constructors.contains(class)).then(|| class.to_owned());
    returned
        .iter()
        .map(|object| match (object, bucket) {
            (ReturnedObject::Instance(class), _) => proved(class),
            (ReturnedObject::Receiver, MethodBucket::Instance) => Some(receiver.to_owned()),
            (ReturnedObject::NewInstance, MethodBucket::Class) => proved(receiver),
            _ => None,
        })
        .collect::<Option<_>>()
        .unwrap_or_default()
}

/// The values one body can return, and where they are read.
struct ReturnedValues<'a> {
    unit: &'a FunctionUnit,
    /// The class and kind of a method.
    member: Option<(&'a str, MethodKind)>,
    params: &'a [String],
    /// The assigned names that may change in a way that no assignment shows.
    changed_unseen: HashSet<String>,
    values: Vec<String>,
}

/// Resolves calls to the objects they return while the object-flow fixpoint
/// runs.
pub(super) struct CallResults<'a> {
    registry: &'a CommandRegistry,
    hierarchy: &'a ClassHierarchy,
    unproved: &'a HashSet<String>,
    /// Unit key → the namespace that its commands resolve in.
    namespaces: HashMap<&'a str, &'a str>,
    procs: HashSet<&'a str>,
    bodies: Vec<(&'a str, ReturnedValues<'a>)>,
}

impl<'a> CallResults<'a> {
    pub(super) fn new(
        cu: &'a CompilationUnit,
        registry: &'a CommandRegistry,
        hierarchy: &'a ClassHierarchy,
        unproved: &'a HashSet<String>,
        exits: &Exits<'_>,
    ) -> Self {
        let module = &cu.ir_module;
        let mut namespaces = HashMap::new();
        let mut bodies = Vec::new();
        for (key, proc) in &module.procedures {
            namespaces.insert(key.as_str(), proc.execution_namespace.as_str());
            if let Some(unit) = cu.procedures.get(key)
                && !module.redefined_procedures.contains(key)
                && !cu.caller_scope.proc_binding_trust.names(key)
                && !exits.may_replace(key)
                && let Some(values) = exits.returned_values(unit, &proc.body)
            {
                bodies.push((
                    key.as_str(),
                    ReturnedValues {
                        unit,
                        member: None,
                        params: &proc.params,
                        changed_unseen: exits.assigned_names_changed_unseen(&proc.body),
                        values,
                    },
                ));
            }
        }
        for (key, method) in &module.methods {
            if let Some(unit) = cu.methods.get(key)
                && !module.redefined_methods.contains_key(key)
                && let Some(values) = exits.returned_values(unit, &method.body)
            {
                let member = Some((method.class_name.as_str(), method.kind));
                bodies.push((
                    key.as_str(),
                    ReturnedValues {
                        unit,
                        member,
                        params: &method.params,
                        changed_unseen: exits.assigned_names_changed_unseen(&method.body),
                        values,
                    },
                ));
            }
        }
        for (key, body) in &module.body_units {
            namespaces.insert(key.as_str(), body.execution_namespace.as_str());
        }
        Self {
            registry,
            hierarchy,
            unproved,
            namespaces,
            procs: module.procedures.keys().map(String::as_str).collect(),
            bodies,
        }
    }

    /// Settle what every body returns from the bindings found so far. Returns
    /// whether anything changed.
    pub(super) fn settle_returns(
        &self,
        facts: &mut ObjectHandleFacts,
        owners: &OwnerIndex,
    ) -> bool {
        let mut changed = false;
        for (key, body) in &self.bodies {
            let scope = ValueScope {
                calls: self,
                facts,
                owners,
                unit: body.unit.cfg.scope_key(),
                body: Some(body),
                member: body.member,
            };
            let mut objects = ReturnedObjects::new();
            for value in &body.values {
                let Some(found) = scope.objects(value, 0) else {
                    objects.clear();
                    break;
                };
                objects.extend(found);
            }
            if objects.is_empty() {
                continue;
            }
            if body.member.is_some() {
                let old = facts
                    .method_returns
                    .insert((*key).to_owned(), objects.clone());
                changed |= old.as_ref() != Some(&objects);
            } else if let (Some(ReturnedObject::Instance(class)), 1) =
                (objects.first(), objects.len())
                && facts.returns_object.get(*key) != Some(class)
            {
                facts
                    .returns_object
                    .insert((*key).to_owned(), class.clone());
                changed = true;
            }
        }
        changed
    }

    /// The classes of the object that `value`, read in `unit`, gives.
    pub(super) fn value_classes(
        &self,
        value: &str,
        unit: &str,
        facts: &ObjectHandleFacts,
        owners: &OwnerIndex,
    ) -> HashSet<String> {
        let scope = ValueScope {
            calls: self,
            facts,
            owners,
            unit,
            body: None,
            member: None,
        };
        instances(scope.objects(value, 0)).unwrap_or_default()
    }

    /// Every `set` of the module that computes its value.
    pub(super) fn computed_sets(
        &self,
        cu: &CompilationUnit,
        facts: &ObjectHandleFacts,
        owners: &OwnerIndex,
    ) -> HashMap<(String, String), Vec<ObjectSet>> {
        let module = &cu.ir_module;
        let procedures = module.procedures.iter().map(|(k, p)| (k.as_str(), &p.body));
        let methods = module.methods.iter().map(|(k, m)| (k.as_str(), &m.body));
        let bodies = module.body_units.iter().map(|(k, b)| (k.as_str(), &b.body));
        let mut sets: HashMap<_, Vec<ObjectSet>> = HashMap::new();
        for (unit, body) in std::iter::once((crate::cfg::TOP_LEVEL_KEY, &module.top_level))
            .chain(procedures)
            .chain(methods)
            .chain(bodies)
        {
            for_each_statement(body, &mut |statement| {
                let Statement::AssignValue {
                    name, value, span, ..
                } = statement
                else {
                    return;
                };
                let key = (owners.owner_for(unit, name).to_owned(), name.clone());
                let made = constructor_class(value, self.registry);
                sets.entry(key).or_default().push(ObjectSet {
                    span: *span,
                    can_be_empty: made.is_none() && facts.can_be_empty(value),
                    is_result: made.is_none() && self.is_result(value),
                    classes: made.map_or_else(
                        || self.value_classes(value, unit, facts, owners),
                        |class| HashSet::from([class.to_owned()]),
                    ),
                });
            });
        }
        for sets in sets.values_mut() {
            sets.sort_by_key(|set| (set.span.start(), set.span.end()));
        }
        sets
    }

    /// Whether `value` is what a command returns, other than a constructor.
    fn is_result(&self, value: &str) -> bool {
        let config = tcl_lexer::LexerConfig::for_profile(self.registry.profile());
        parse_command_substitution_with_config(value.trim(), config).is_some_and(|(_, args)| {
            let makes = |word: &String| self.registry.is_manufacturer_method(word);
            !args.first().is_some_and(makes)
        })
    }

    fn class(&self, name: &str) -> Option<&'a str> {
        self.hierarchy
            .classes
            .get_key_value(name)
            .map(|(key, _)| key.as_str())
    }
}

/// The classes of `objects` when each one is an instance of a known class.
fn instances(objects: Option<ReturnedObjects>) -> Option<HashSet<String>> {
    objects?
        .into_iter()
        .map(|object| match object {
            ReturnedObject::Instance(class) => Some(class),
            ReturnedObject::Receiver | ReturnedObject::NewInstance => None,
        })
        .collect()
}

/// The place where a value is read.
struct ValueScope<'a, 'f> {
    calls: &'f CallResults<'a>,
    facts: &'f ObjectHandleFacts,
    owners: &'f OwnerIndex,
    unit: &'f str,
    /// The body whose own assignments decide a variable first.
    body: Option<&'f ReturnedValues<'a>>,
    member: Option<(&'a str, MethodKind)>,
}

impl ValueScope<'_, '_> {
    /// The objects `value` can be, or `None` when one of them is not known.
    fn objects(&self, value: &str, depth: u8) -> Option<ReturnedObjects> {
        if depth > MAX_VALUE_DEPTH {
            return None;
        }
        let config = tcl_lexer::LexerConfig::for_profile(self.calls.registry.profile());
        if let Some(name) = deref_arg_var(value, config) {
            return self.variable(name, depth);
        }
        let (head, args) = parse_command_substitution_with_config(value.trim(), config)?;
        self.call(&head, &args, depth)
    }

    fn variable(&self, name: &str, depth: u8) -> Option<ReturnedObjects> {
        let owner = self.owners.owner_for(self.unit, name);
        if owner == self.unit
            && let Some(body) = self.body
        {
            match assigned_values(body, name) {
                LocalValues::Unassigned => {}
                LocalValues::Unknown => return None,
                LocalValues::Assigned(values) => {
                    let mut objects = ReturnedObjects::new();
                    for value in values {
                        objects.extend(self.objects(&value, depth + 1)?);
                    }
                    return Some(objects);
                }
            }
        }
        let classes = self
            .facts
            .by_scope
            .get(&(owner.to_owned(), name.to_owned()))?;
        Some(
            classes
                .iter()
                .cloned()
                .map(ReturnedObject::Instance)
                .collect(),
        )
    }

    fn call(&self, head: &str, args: &[String], depth: u8) -> Option<ReturnedObjects> {
        let method = args.first().map(String::as_str);
        if head.starts_with(['$', '[']) {
            let method = method?;
            let mut classes = HashSet::new();
            for object in self.objects(head, depth + 1)? {
                let ReturnedObject::Instance(receiver) = object else {
                    return None;
                };
                classes.extend(self.result((&receiver, MethodBucket::Instance), method)?);
            }
            return Some(classes.into_iter().map(ReturnedObject::Instance).collect());
        }
        if let Some((class, kind)) = self.member
            && let Some(objects) = self.own_call(head, method, class, kind)
        {
            return Some(objects);
        }
        self.command(head, method)
    }

    /// `[self]`, `[my new]` and `[my method]` in a body of `class`.
    fn own_call(
        &self,
        head: &str,
        method: Option<&str>,
        class: &str,
        kind: MethodKind,
    ) -> Option<ReturnedObjects> {
        let registry = self.calls.registry;
        let class_side = kind == MethodKind::ClassMethod;
        if registry.is_self_receiver_call(head, method) {
            return (!class_side).then(|| ReturnedObjects::from([ReturnedObject::Receiver]));
        }
        if registry.method_dispatch_keyword(head) != Some(MethodDispatchKind::SelfDispatch) {
            return None;
        }
        let method = method?;
        if class_side && registry.is_manufacturer_method(method) {
            return Some(ReturnedObjects::from([ReturnedObject::NewInstance]));
        }
        let hierarchy = self.calls.hierarchy;
        if class_side || hierarchy.subclass_provides_method(class, method) {
            return None;
        }
        let (provider, _) =
            hierarchy.dispatch_provider(class, method, false, MethodBucket::Instance)?;
        self.facts
            .method_returns
            .get(&format!("{provider}::{method}"))
            .cloned()
    }

    /// A call whose head is a plain word: a procedure or a class.
    fn command(&self, head: &str, method: Option<&str>) -> Option<ReturnedObjects> {
        let calls = self.calls;
        let namespace = calls.namespaces.get(self.unit).copied().unwrap_or("::");
        let instance = |class: &str| Some(BTreeSet::from([ReturnedObject::Instance(class.into())]));
        for candidate in command_resolution_candidates(namespace, &[] as &[&str], head) {
            if let Some(class) = self.facts.returns_object.get(&candidate) {
                return instance(class);
            }
            if calls.procs.contains(candidate.as_str()) {
                return None;
            }
            let Some(class) = calls.class(&candidate) else {
                continue;
            };
            let method = method?;
            if calls.registry.is_manufacturer_method(method) {
                return (!calls.unproved.contains(class)).then(|| instance(class))?;
            }
            let classes = self.result((class, MethodBucket::Class), method)?;
            return Some(classes.into_iter().map(ReturnedObject::Instance).collect());
        }
        None
    }

    fn result(&self, receiver: (&str, MethodBucket), method: &str) -> Option<HashSet<String>> {
        let classes = method_result_classes(self.facts, self.calls.hierarchy, receiver, method);
        (!classes.is_empty() && classes.is_disjoint(self.calls.unproved)).then_some(classes)
    }
}

/// What is known of the local `name` from the body that reads it.
enum LocalValues {
    /// The body does not assign it.
    Unassigned,
    /// Something other than a plain `set` may write it.
    Unknown,
    Assigned(Vec<String>),
}

fn assigned_values(body: &ReturnedValues, name: &str) -> LocalValues {
    if body.params.iter().any(|param| param == name) {
        return LocalValues::Unknown;
    }
    let unit = body.unit;
    let mut values = Vec::new();
    for block in unit.ssa.blocks.values() {
        for statement in &block.statements {
            if !statement
                .defs
                .keys()
                .any(|symbol| unit.ssa.var_name(*symbol) == name)
            {
                continue;
            }
            match &statement.statement {
                Statement::AssignValue { value, .. } => values.push(value.clone()),
                _ => return LocalValues::Unknown,
            }
        }
    }
    if values.is_empty() {
        LocalValues::Unassigned
    } else if body.changed_unseen.contains(name) || name.contains("::") {
        LocalValues::Unknown
    } else {
        LocalValues::Assigned(values)
    }
}
