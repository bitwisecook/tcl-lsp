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

//! Which methods an object or class offers to an external call, and lists.

use crate::interp::Interp;
use std::collections::{BTreeSet, HashSet};
use tcl_core_types::OoId;
use tcl_native_model::native_tcloo_method_definition::NativeTclooMethodPayloadType;
use tcl_syntax::tcloo_visibility::{
    tcloo_external_reach, tcloo_listed_methods, tcloo_listing_order, TclooExternalReach,
    TclooMethodRecord, TclooParents, TclooReceiver,
};

/// A holder of method records: an object, or a class for its instances.
type Provider = (OoId, bool);

/// The methods of `oo::object` and `oo::class` that no method table holds.
const OBJECT_CORE: [&[u8]; 4] = [b"destroy", b"eval", b"variable", b"varname"];
const CLASS_CORE: [&[u8]; 3] = [b"create", b"createWithNamespace", b"new"];

/// Whether a call may run a provider's method: an internal call may run any.
pub(in super::super) fn provider_is_open(
    reach: Option<&TclooExternalReach<OoId>>,
    (provider, is_object): Provider,
) -> bool {
    reach.is_none_or(|reach| {
        if is_object {
            reach.object
        } else {
            reach.classes.contains(&provider)
        }
    })
}

impl Interp {
    /// The classes directly above `class`; one with no superclass of its own
    /// derives from `oo::object`.
    fn oo_parents(&self, class: OoId) -> TclooParents<OoId> {
        let state = self.oo.borrow();
        let (mut superclasses, mixins) = state
            .classes
            .get(&class)
            .map(|class| (class.supers.clone(), class.mixins.clone()))
            .unwrap_or_default();
        if superclasses.is_empty() && Some(class) != state.object_root {
            superclasses.extend(state.object_root);
        }
        TclooParents {
            mixins,
            superclasses,
        }
    }

    /// Whether `provider` answers `method` itself, without a method table.
    fn core_method(&self, (provider, is_object): Provider, method: &[u8]) -> Option<bool> {
        if is_object {
            return None;
        }
        let state = self.oo.borrow();
        let core = if Some(provider) == state.object_root {
            NativeTclooMethodPayloadType::object_core_fallback(method)
        } else if Some(provider) == state.class_root {
            NativeTclooMethodPayloadType::class_core_fallback(method)
        } else {
            None
        };
        match core {
            Some(NativeTclooMethodPayloadType::Core(core)) => Some(core.public()),
            _ => None,
        }
    }

    /// Whether the record that `provider` holds for `method` is exported, if
    /// it holds one that is not private.
    fn method_record(&self, provider: Provider, method: &[u8]) -> Option<bool> {
        let (entity, is_object) = provider;
        {
            let state = self.oo.borrow();
            let (methods, exported, unexported, private) = if is_object {
                // The class `oo::class` cannot make a class without a name.
                if Some(entity) == state.class_root && method == b"new" {
                    return Some(false);
                }
                let object = state.objects.get(&entity)?;
                (
                    &object.methods,
                    &object.exported,
                    &object.unexported,
                    &object.private,
                )
            } else {
                let class = state.classes.get(&entity)?;
                (
                    &class.methods,
                    &class.exported,
                    &class.unexported,
                    &class.private,
                )
            };
            if private.contains(method) {
                return None;
            }
            if unexported.contains(method) {
                return Some(false);
            }
            if exported.contains(method) || methods.contains_key(method) {
                return Some(true);
            }
        }
        self.core_method(provider, method)
    }

    /// Where an external call to `object` finds `method`.
    pub(in super::super) fn external_object_reach(
        &self,
        object: OoId,
        method: &[u8],
    ) -> TclooExternalReach<OoId> {
        let owner = {
            let state = self.oo.borrow();
            state
                .objects
                .get(&object)
                .map(|owner| (owner.mixins.clone(), owner.class))
        };
        let Some((mixins, class)) = owner else {
            return TclooExternalReach {
                object: false,
                classes: HashSet::new(),
            };
        };
        let receiver = TclooReceiver {
            record: self.method_record((object, true), method),
            mixins: &mixins,
            class,
            unexport_spares_mixins: self.runtime_version() >= tcl_dialect::TclVersion::V9_0,
        };
        self.external_reach(&receiver, method)
    }

    /// Where an external call to an instance of `class` finds `method`.
    pub(in super::super) fn external_class_reach(
        &self,
        class: OoId,
        method: &[u8],
    ) -> TclooExternalReach<OoId> {
        let receiver = TclooReceiver {
            record: None,
            mixins: &[],
            class,
            unexport_spares_mixins: true,
        };
        self.external_reach(&receiver, method)
    }

    fn external_reach(
        &self,
        receiver: &TclooReceiver<'_, OoId>,
        method: &[u8],
    ) -> TclooExternalReach<OoId> {
        tcloo_external_reach(
            receiver,
            |class| self.oo_parents(class),
            |class| self.method_record((class, false), method),
        )
    }

    /// Whether an external call to `object` reaches the method of `oo::object`
    /// or `oo::class` that no method table holds.
    pub(in super::super) fn external_core_is_open(&self, object: OoId, method: &[u8]) -> bool {
        let reach = self.external_object_reach(object, method);
        reach
            .classes
            .iter()
            .any(|class| self.core_method((*class, false), method).is_some())
    }

    /// Names callable on `object`: from outside, or with `internal` through `my`.
    pub(in super::super) fn object_method_names(
        &self,
        object: OoId,
        internal: bool,
    ) -> BTreeSet<Vec<u8>> {
        let roots: Vec<OoId> = {
            let state = self.oo.borrow();
            state.objects.get(&object).map_or_else(Vec::new, |owner| {
                std::iter::once(owner.class)
                    .chain(owner.mixins.iter().copied())
                    .collect()
            })
        };
        self.listed_methods(Some(object), roots, internal)
    }

    /// Names callable on an instance of `class`.
    pub(in super::super) fn class_method_names(
        &self,
        class: OoId,
        internal: bool,
    ) -> BTreeSet<Vec<u8>> {
        self.listed_methods(None, vec![class], internal)
    }

    fn listed_methods(
        &self,
        object: Option<OoId>,
        roots: Vec<OoId>,
        internal: bool,
    ) -> BTreeSet<Vec<u8>> {
        let classes = tcloo_listing_order(roots.into_iter(), |class| self.oo_parents(class));
        let providers = object
            .map(|object| (object, true))
            .into_iter()
            .chain(classes.into_iter().map(|class| (class, false)));
        let mut records = Vec::new();
        for provider in providers {
            for name in self.recorded_names(provider) {
                if let Some(exported) = self.method_record(provider, &name) {
                    let implemented = self.oo_has_method(provider.0, &name, provider.1)
                        || self.core_method(provider, &name).is_some();
                    records.push(TclooMethodRecord {
                        name,
                        exported,
                        implemented,
                    });
                }
            }
        }
        tcloo_listed_methods(records, !internal)
    }

    /// Every name that `provider` holds a method or an export mark for.
    fn recorded_names(&self, (entity, is_object): Provider) -> BTreeSet<Vec<u8>> {
        let state = self.oo.borrow();
        let mut names = BTreeSet::new();
        if is_object {
            if let Some(object) = state.objects.get(&entity) {
                names.extend(object.methods.keys().cloned());
                names.extend(object.exported.iter().cloned());
                names.extend(object.unexported.iter().cloned());
                if Some(entity) == state.class_root {
                    names.insert(b"new".to_vec());
                }
            }
        } else if let Some(class) = state.classes.get(&entity) {
            names.extend(class.methods.keys().cloned());
            names.extend(class.exported.iter().cloned());
            names.extend(class.unexported.iter().cloned());
            if Some(entity) == state.object_root {
                names.extend(OBJECT_CORE.iter().map(|name| name.to_vec()));
            } else if Some(entity) == state.class_root {
                names.extend(CLASS_CORE.iter().map(|name| name.to_vec()));
            }
        }
        names
    }
}
