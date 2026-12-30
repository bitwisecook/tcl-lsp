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

//! Method resolution order: class linearisation, object precedence, visibility and the method chain of one invocation.

use super::{
    FilterStep, Method, OoState, Step, StepRole, method_report_bytes, native_context,
    native_method_cache, object_message,
};
use crate::interp::Vm;
use crate::value::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use tcl_dialect::TclVersion;
use tcl_native_model::native_tcloo_method_definition::NativeTclooMethodReportRole;
use tcl_runtime_api::{Completion, OoId};
use tcl_syntax::mro::{MroError, tcloo_linearise};
use tcl_syntax::tcloo_visibility::{
    TclooExternalReach, TclooMethodRecord, TclooParents, TclooReceiver, tcloo_external_reach,
    tcloo_listed_methods, tcloo_listing_order,
};

impl OoState {
    /// Build the `(supers, mixins)` maps `tcloo_linearise` consumes from the
    /// live class registry, injecting `oo::object` as the implicit root of any
    /// class with no declared superclass (mirroring `TclOO`, where every class
    /// ultimately derives from `oo::object`).
    fn linearise_maps(&self) -> (HashMap<OoId, Vec<OoId>>, HashMap<OoId, Vec<OoId>>) {
        let mut supers = HashMap::with_capacity(self.classes.len());
        let mut mixins = HashMap::with_capacity(self.classes.len());
        for (name, c) in &self.classes {
            let mut sup = c.supers.clone();
            if sup.is_empty()
                && Some(*name) != self.object_root
                && let Some(root) = self.object_root
            {
                sup.push(root);
            }
            supers.insert(*name, sup);
            mixins.insert(*name, c.mixins.clone());
        }
        (supers, mixins)
    }

    /// The class-side linearisation, delegated to the compiler's faithful
    /// `TclOO` algorithm ([`tcloo_linearise`]: the two-pass mixin/super split with
    /// late-placement dedup from `tclOOCall.c`, correct for nested mixins and
    /// diamonds where a naive per-class DFS is not). Used for constructor /
    /// destructor chains and `info class properties -all`.
    pub(super) fn class_linear_of(&self, class_key: OoId) -> Vec<Step> {
        let (supers, mixins) = self.linearise_maps();
        class_steps(tcloo_linearise(&class_key, &supers, &mixins), class_key)
    }

    /// The full method-search precedence for an object: its per-object mixins
    /// (each linearised as a class), then the object's own methods, then its
    /// class MRO — keep-last deduped so a shared class defers to its
    /// most-derived position.
    pub(super) fn object_precedence(&self, obj_key: OoId) -> Vec<Step> {
        let Some(obj) = self.objects.get(&obj_key) else {
            return Vec::new();
        };
        let (supers, mixins) = self.linearise_maps();
        let mut out: Vec<Step> = Vec::new();
        for mx in &obj.mixins {
            out.extend(class_steps(tcloo_linearise(mx, &supers, &mixins), *mx));
        }
        out.push(Step {
            method_owner: None,
            provider: obj_key,
            is_object: true,
            role: StepRole::Method,
        });
        out.extend(class_steps(
            tcloo_linearise(&obj.class, &supers, &mixins),
            obj.class,
        ));
        keep_last(&out)
    }

    /// The `Method` a step provides for `name`, if any.
    pub(super) fn step_method(&self, step: &Step, name: &str) -> Option<Method> {
        if step.is_object {
            self.objects.get(&step.provider)?.methods.get(name)
        } else {
            self.classes.get(&step.provider)?.methods.get(name)
        }
    }

    /// The filter steps wrapping a call: the filter names declared along
    /// `precedence` (object mixins, the object, then its class MRO), each first
    /// occurrence kept, and for each name one step per provider implementing
    /// it, in precedence order. A declared filter nobody implements adds
    /// nothing.
    pub(super) fn active_filters(&self, precedence: &[Step]) -> Vec<Step> {
        let mut names: Vec<FilterStep> = Vec::new();
        for step in precedence {
            let declared = if step.is_object {
                self.objects.get(&step.provider).map(|o| &o.filters)
            } else {
                self.classes.get(&step.provider).map(|c| &c.filters)
            };
            // A name never interned as a method key has no implementation.
            for name in declared.into_iter().flatten() {
                if let Some(key) = self.method_keys.get(name)
                    && !names.iter().any(|filter| filter.name == *key)
                {
                    names.push(FilterStep {
                        name: key.clone(),
                        declarer: step.provider,
                        declared_on_object: step.is_object,
                    });
                }
            }
        }
        let mut out = Vec::new();
        for filter in names {
            let steps: Vec<Step> = precedence
                .iter()
                .filter(|s| {
                    self.step_method(s, &filter.name)
                        .is_some_and(|m| !m.visibility_only)
                })
                .cloned()
                .collect();
            for mut step in native_method_cache::retain_owners(
                self,
                steps,
                &filter.name,
                NativeTclooMethodReportRole::Named,
            ) {
                step.role = StepRole::Filter(filter.clone());
                out.push(step);
            }
        }
        out
    }

    /// The `unknown` handlers along `precedence`, as `Unknown` steps.
    pub(super) fn unknown_handlers(&self, precedence: &[Step]) -> Vec<Step> {
        let steps: Vec<Step> = precedence
            .iter()
            .filter(|s| {
                self.step_method(s, "unknown")
                    .is_some_and(|m| !m.visibility_only)
            })
            .cloned()
            .collect();
        native_method_cache::retain_owners(
            self,
            steps,
            "unknown",
            NativeTclooMethodReportRole::Named,
        )
        .into_iter()
        .map(|step| Step {
            role: StepRole::Unknown,
            ..step
        })
        .collect()
    }

    /// Whether `name` is exported for external dispatch at `step` (the
    /// per-provider `export`/`unexport` overrides beat the method's default).
    pub(super) fn step_exported(&self, step: &Step, name: &str) -> bool {
        let (exported, unexported, dflt) = if step.is_object {
            let o = self.objects.get(&step.provider);
            (
                o.is_some_and(|o| o.exported.contains(name)),
                o.is_some_and(|o| o.unexported.contains(name)),
                o.and_then(|o| o.methods.get(name)).map(|m| m.exported),
            )
        } else {
            let c = self.classes.get(&step.provider);
            (
                c.is_some_and(|c| c.exported.contains(name)),
                c.is_some_and(|c| c.unexported.contains(name)),
                c.and_then(|c| c.methods.get(name)).map(|m| m.exported),
            )
        };
        if unexported {
            return false;
        }
        exported || dflt.unwrap_or(false)
    }

    /// Whether `step` holds a non-private record or an export override for
    /// `name`; C's `unexport` and `export` create such a record.
    pub(super) fn step_declares_visibility(&self, step: &Step, name: &str) -> bool {
        let (methods, exported, unexported) = if step.is_object {
            let Some(object) = self.objects.get(&step.provider) else {
                return false;
            };
            (&object.methods, &object.exported, &object.unexported)
        } else {
            let Some(class) = self.classes.get(&step.provider) else {
                return false;
            };
            (&class.methods, &class.exported, &class.unexported)
        };
        exported.contains(name)
            || unexported.contains(name)
            || methods
                .owner(name)
                .is_some_and(|method| !method.borrow().private)
    }

    /// The classes directly above `class`; one with no superclass of its own
    /// derives from `oo::object`.
    fn parents(&self, class: OoId) -> TclooParents<OoId> {
        let (mut superclasses, mixins) = self
            .classes
            .get(&class)
            .map_or_default(|class| (class.supers.clone(), class.mixins.clone()));
        if superclasses.is_empty() && Some(class) != self.object_root {
            superclasses.extend(self.object_root);
        }
        TclooParents {
            mixins,
            superclasses,
        }
    }

    /// Whether the record that `step` holds for `name` is exported, if it holds
    /// one that is not private.
    fn step_record(&self, step: &Step, name: &str) -> Option<bool> {
        if self.step_declares_visibility(step, name) {
            return Some(self.step_exported(step, name));
        }
        let builtin = !step.is_object
            && Some(step.provider) == self.object_root
            && super::OBJECT_BUILTINS.contains(&name);
        builtin.then_some(false)
    }

    /// The steps whose `name` an external call to the object may run.
    pub(super) fn external_object_reach(
        &self,
        object: OoId,
        name: &str,
        version: TclVersion,
    ) -> TclooExternalReach<OoId> {
        let Some(owner) = self.objects.get(&object) else {
            return TclooExternalReach {
                object: false,
                classes: HashSet::new(),
            };
        };
        let receiver = TclooReceiver {
            record: self.step_record(&provider_step(object, true), name),
            mixins: &owner.mixins,
            class: owner.class,
            unexport_spares_mixins: version >= TclVersion::V9_0,
        };
        self.external_reach(&receiver, name)
    }

    /// The steps whose `name` an external call to an instance of `class` may run.
    pub(super) fn external_class_reach(&self, class: OoId, name: &str) -> TclooExternalReach<OoId> {
        let receiver = TclooReceiver {
            record: None,
            mixins: &[],
            class,
            unexport_spares_mixins: true,
        };
        self.external_reach(&receiver, name)
    }

    fn external_reach(
        &self,
        receiver: &TclooReceiver<'_, OoId>,
        name: &str,
    ) -> TclooExternalReach<OoId> {
        tcloo_external_reach(
            receiver,
            |class| self.parents(class),
            |class| self.step_record(&provider_step(class, false), name),
        )
    }

    /// Names callable on `object`: from outside, or with `internal` through `my`.
    pub(super) fn object_method_names(&self, object: OoId, internal: bool) -> BTreeSet<String> {
        let Some(owner) = self.objects.get(&object) else {
            return BTreeSet::new();
        };
        let roots = std::iter::once(owner.class).chain(owner.mixins.iter().copied());
        self.listed_methods(Some(object), roots, internal)
    }

    /// Names callable on an instance of `class`.
    pub(super) fn class_method_names(&self, class: OoId, internal: bool) -> BTreeSet<String> {
        self.listed_methods(None, std::iter::once(class), internal)
    }

    fn listed_methods(
        &self,
        object: Option<OoId>,
        roots: impl DoubleEndedIterator<Item = OoId>,
        internal: bool,
    ) -> BTreeSet<String> {
        let mut records = Vec::new();
        let object = object.map(|object| provider_step(object, true));
        let classes = tcloo_listing_order(roots, |class| self.parents(class));
        let classes = classes.into_iter().map(|class| provider_step(class, false));
        for step in object.into_iter().chain(classes) {
            for name in self.recorded_names(&step) {
                let Some(exported) = self.step_record(&step, &name) else {
                    continue;
                };
                let implemented = self.step_method(&step, &name).map_or_else(
                    || {
                        super::OBJECT_BUILTINS.contains(&name.as_str())
                            && !step.is_object
                            && Some(step.provider) == self.object_root
                    },
                    |method| !method.visibility_only && !method.private,
                );
                records.push(TclooMethodRecord {
                    name,
                    exported,
                    implemented,
                });
            }
        }
        tcloo_listed_methods(records, !internal)
    }

    /// Every name that `step` holds a method or an export mark for.
    fn recorded_names(&self, step: &Step) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        if step.is_object {
            if let Some(object) = self.objects.get(&step.provider) {
                names.extend(object.methods.keys().cloned());
                names.extend(object.exported.iter().cloned());
                names.extend(object.unexported.iter().cloned());
            }
        } else if let Some(class) = self.classes.get(&step.provider) {
            names.extend(class.methods.keys().cloned());
            names.extend(class.exported.iter().cloned());
            names.extend(class.unexported.iter().cloned());
            if Some(step.provider) == self.object_root {
                names.extend(super::OBJECT_BUILTINS.map(str::to_owned));
            }
        }
        names
    }
}

fn provider_step(provider: OoId, is_object: bool) -> Step {
    Step {
        method_owner: None,
        provider,
        is_object,
        role: StepRole::Method,
    }
}

/// Whether a call may run the step: every step is open to an internal call.
pub(super) fn step_is_open(reach: Option<&TclooExternalReach<OoId>>, step: &Step) -> bool {
    reach.is_none_or(|reach| {
        if step.is_object {
            reach.object
        } else {
            reach.classes.contains(&step.provider)
        }
    })
}

/// Map a [`tcloo_linearise`] result into class-facet [`Step`]s, degrading to the
/// class itself when linearisation fails (a superclass cycle involving it, or a
/// pathological depth `tcloo_linearise` refuses to expand).
fn class_steps(chain: Result<Vec<OoId>, MroError>, fallback: OoId) -> Vec<Step> {
    match chain {
        Ok(classes) => classes
            .into_iter()
            .map(|c| Step {
                method_owner: None,
                provider: c,
                is_object: false,
                role: StepRole::Method,
            })
            .collect(),
        Err(_) => vec![Step {
            method_owner: None,
            provider: fallback,
            is_object: false,
            role: StepRole::Method,
        }],
    }
}

/// Keep-last dedup of a step list on `(provider, is_object)`: each entry
/// survives only at its last position (deferring shared bases past their
/// descendants), preserving order otherwise.
fn keep_last(steps: &[Step]) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    for (i, s) in steps.iter().enumerate() {
        let later = steps[i + 1..]
            .iter()
            .any(|t| t.provider == s.provider && t.is_object == s.is_object);
        if !later {
            out.push(s.clone());
        }
    }
    out
}

pub(super) fn invocation_method_chain(
    vm: &mut Vm,
    obj_key: OoId,
    method: &str,
    original_method: &Value,
    external: bool,
) -> Result<Option<native_method_cache::ReachedMethodChain>, Completion<Value>> {
    let caller_scope = native_context::current_method(vm).and_then(|frame| {
        frame
            .chain
            .get(frame.index)
            .filter(|step| !step.is_object || frame.object == obj_key)
            .map(|step| (step.provider, step.is_object))
    });
    let precedence = vm.oo.object_precedence(obj_key);
    let cacheable = !precedence.iter().any(|step| {
        let methods = if step.is_object {
            vm.oo
                .objects
                .get(&step.provider)
                .map(|object| &object.methods)
        } else {
            vm.oo
                .classes
                .get(&step.provider)
                .map(|class| &class.methods)
        };
        methods.is_some_and(|methods| methods.values().any(|method| method.borrow().private))
    });
    let cached = if cacheable {
        native_method_cache::lookup(vm, obj_key, method, original_method, external)
            .map_err(|error| crate::command::completion_from_cmd_error(vm, error))?
    } else {
        None
    };
    Ok(Some(if let Some(chain) = cached {
        chain
    } else {
        let reach = external.then(|| {
            vm.oo
                .external_object_reach(obj_key, method, vm.runtime_version())
        });
        let mut chain: Vec<Step> = precedence
            .into_iter()
            .filter(|step| {
                vm.oo.step_method(step, method).is_some_and(|method| {
                    !method.visibility_only
                        && if method.private {
                            caller_scope == Some((step.provider, step.is_object))
                        } else {
                            step_is_open(reach.as_ref(), step)
                        }
                })
            })
            .collect();
        if let Some(position) = chain.iter().position(|step| {
            caller_scope == Some((step.provider, step.is_object))
                && vm
                    .oo
                    .step_method(step, method)
                    .is_some_and(|method| method.private)
        }) {
            let private = chain.remove(position);
            chain.insert(0, private);
        }

        if chain.is_empty() {
            return Ok(None);
        }
        let chain = native_method_cache::retain_owners(
            &vm.oo,
            chain,
            method,
            NativeTclooMethodReportRole::Named,
        );
        if cacheable {
            match native_method_cache::remember(
                vm,
                obj_key,
                method,
                original_method,
                external,
                Rc::new(chain),
            ) {
                Ok(chain) => chain,
                Err(error) => {
                    return Err(crate::command::completion_from_cmd_error(vm, error));
                }
            }
        } else {
            chain.into()
        }
    }))
}

/// Whether a call may run `oo::object`'s own `variable`, `varname` or `eval`,
/// which are unexported.
pub(super) fn object_builtin_is_open(vm: &Vm, obj_key: OoId, method: &str, external: bool) -> bool {
    !external
        || vm.oo.object_root.is_some_and(|root| {
            vm.oo
                .external_object_reach(obj_key, method, vm.runtime_version())
                .classes
                .contains(&root)
        })
}

pub(super) fn unknown_method(
    vm: &Vm,
    obj_key: OoId,
    method: &str,
    external: bool,
) -> Completion<Value> {
    let written = method_report_bytes(vm, method);
    let code = Value::list(vec![
        Value::string("TCL"),
        Value::string("LOOKUP"),
        Value::string("METHOD"),
        Value::from_native_string_bytes(written.clone()),
    ]);
    let refuse = |message: Vec<u8>| {
        Completion::new_error_metadata(
            tcl_runtime_api::Code::Error,
            Value::from_native_string_bytes(message),
            Value::list(vec![Value::string("-errorcode"), code]),
        )
    };
    let names = vm.oo.object_method_names(obj_key, !external);
    if names.is_empty() {
        return refuse(object_message(
            vm,
            obj_key,
            b"object \"",
            b"\" has no visible methods",
        ));
    }
    let mut names: Vec<_> = names
        .iter()
        .map(|name| method_report_bytes(vm, name))
        .collect();
    if !external {
        // `my` also reaches `oo::object`'s unexported built-ins.
        names.extend(super::OBJECT_BUILTINS.map(|name| name.as_bytes().to_vec()));
    }
    names.sort();
    names.dedup();
    let mut message = b"unknown method \"".to_vec();
    message.extend_from_slice(&written);
    message.extend_from_slice(b"\": must be ");
    message.extend_from_slice(&tcl_cmd_core::prefix::tcloo_choice_list_bytes(&names));
    refuse(message)
}
