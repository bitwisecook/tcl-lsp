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

//! Variable table selection without inverting a namespace display string.

use super::{
    CellGeneration, CellIdentity, CellOwner, Place, ResolveContext, authored_namespace_place, place,
};
use tcl_core_types::ByteNamespacePath;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_syntax::naming::{NativeNameProtocol, NativeNameQualification};

impl ResolveContext {
    /// Select a retained current namespace without closing the namespace or contents world.
    #[must_use]
    pub fn with_namespace_identity(mut self, key: SourceNamespaceKey) -> Self {
        if let Some(display) = key.display() {
            self.namespace = display;
        }
        self.namespace_identities.insert(key.clone());
        self.namespace_identity = Some(key);
        self
    }

    /// Retain the selected namespace table and reached table inventory.
    /// Native geometry and incarnation remain authoritative when displays collide.
    pub fn retain_namespace_world(
        &mut self,
        current: SourceNamespaceKey,
        namespaces: impl IntoIterator<Item = SourceNamespaceKey>,
        protocol: Option<NativeNameProtocol>,
    ) {
        if let Some(display) = current.display() {
            self.namespace = display;
        }
        self.namespace_known = true;
        self.namespace_addressable_identities = namespaces.into_iter().collect();
        self.namespace_identities = self.namespace_addressable_identities.clone();
        self.namespace_identities.insert(current.clone());
        self.namespace_identity = Some(current);
        self.namespace_name_protocol = protocol;
    }

    /// Exact namespace footprint retained by a scoped unresolved access.
    pub(crate) fn namespace_footprint(&self, place: &Place) -> Option<SourceNamespaceKey> {
        if let Some(cell) = &place.cell {
            return match &cell.owner {
                CellOwner::NamespaceIdentity(namespace) => Some(namespace.as_ref().clone()),
                CellOwner::Namespace(namespace) => Some(SourceNamespaceKey::authored(namespace)),
                _ => None,
            };
        }
        // Legacy symbolic footprints never select an actual namespace by display.
        self.namespace_identity
            .as_ref()
            .is_none_or(|key| matches!(key, SourceNamespaceKey::Authored(_)))
            .then(|| SourceNamespaceKey::authored(&place.ns))
    }

    /// Native WRITE/UNSET publication callbacks after the original cell and links resolve.
    pub(super) fn authored_static_observer_may_run(
        &self,
        place: &Place,
        operation: tcl_registry::TraceOperation,
    ) -> bool {
        use tcl_runtime_api::authored_tmm::TmmStaticExecutionContext;
        if !matches!(
            operation,
            tcl_registry::TraceOperation::Write | tcl_registry::TraceOperation::Unset
        ) {
            return false;
        }
        let Some(receipt) = &self.authored_tmm_static else {
            return false;
        };
        if receipt.context == Some(TmmStaticExecutionContext::ExecutingWorker) {
            return false;
        }
        place
            .cell
            .as_ref()
            .and_then(authored_static_cell_owner)
            .and_then(SourceNamespaceKey::native_context)
            == Some(&receipt.namespace)
            && !receipt.outward_observers.permits_no_callbacks()
    }

    /// Original root namespace table from the retained inventory.
    pub(crate) fn root_namespace_identity(&self) -> Option<SourceNamespaceKey> {
        self.identity_for_path(&ByteNamespacePath::root())
            .or_else(|| {
                self.namespace_identity
                    .as_ref()
                    .filter(|identity| matches!(identity, SourceNamespaceKey::Authored(_)))
                    .map(|_| SourceNamespaceKey::authored("::"))
            })
    }

    fn identity_for_path(&self, path: &ByteNamespacePath) -> Option<SourceNamespaceKey> {
        let mut candidates = self
            .namespace_addressable_identities
            .iter()
            .filter(|key| key.exact_native_path() == Some(path));
        let first = candidates.next()?.clone();
        candidates.next().is_none().then_some(first)
    }

    /// Resolve an original written namespace operand using retained components.
    pub(crate) fn namespace_identity_for_written(
        &self,
        written: &str,
    ) -> Option<SourceNamespaceKey> {
        let current = self.namespace_identity.as_ref()?;
        if let SourceNamespaceKey::Authored(namespace) = current {
            return Some(SourceNamespaceKey::authored(
                tcl_syntax::naming::qualify_namespace(namespace, written),
            ));
        }
        let protocol = self.namespace_name_protocol?;
        if protocol.is_jim084() {
            let object = self.namespace_objects.get(current)?;
            let selected = protocol
                .namespace_address_input(
                    tcl_syntax::naming::NativeNameContext::with_jim_namespace(
                        current.exact_native_path()?,
                        object.as_bytes(),
                    ),
                    written.as_bytes(),
                )
                .ok()?;
            let mut keys = self.namespace_objects.iter().filter(|(key, object)| {
                self.namespace_addressable_identities.contains(*key)
                    && object.as_bytes() == selected.selected()
            });
            let (key, _) = keys.next()?;
            return keys.next().is_none().then(|| key.clone());
        }
        let path = protocol
            .namespace_address_path(
                tcl_syntax::naming::NativeNameContext::new(current.exact_native_path()?),
                written.as_bytes(),
            )
            .ok()?;
        self.identity_for_path(&path)
    }

    /// Select an existing namespace from an authentic current operand, with
    /// authored metadata and retained native object components kept separate.
    pub(crate) fn namespace_identity_for_original_input(
        &self,
        input: &crate::signature_scan::scope::SignatureSourceNameInput,
    ) -> Option<SourceNamespaceKey> {
        if !input.is_current(self) {
            return None;
        }
        let protocol = input.policy().recipe();
        let current = self.namespace_identity.as_ref()?;
        let authored_path;
        let current_path = if let Some(path) = current.exact_native_path() {
            path
        } else if let SourceNamespaceKey::Authored(namespace) = current {
            authored_path = if protocol.is_jim084() {
                ByteNamespacePath::root()
            } else {
                protocol
                    .namespace_address_path(
                        tcl_syntax::naming::NativeNameContext::root(),
                        namespace.as_bytes(),
                    )
                    .ok()?
            };
            &authored_path
        } else {
            return None;
        };
        if protocol.is_jim084() {
            let authored_object;
            let object = if let Some(object) = self.namespace_objects.get(current) {
                object.as_bytes()
            } else if let SourceNamespaceKey::Authored(namespace) = current {
                authored_object = tcl_syntax::naming::unroot_rooted_key_bytes(namespace.as_bytes())
                    .unwrap_or(namespace.as_bytes())
                    .to_vec();
                authored_object.as_slice()
            } else {
                return None;
            };
            let selected = protocol
                .namespace_address_input(
                    tcl_syntax::naming::NativeNameContext::with_jim_namespace(current_path, object),
                    input.bytes(),
                )
                .ok()?;
            let mut candidates = self.namespace_addressable_identities.iter().filter(|key| {
                self.namespace_objects.get(*key).map_or_else(
                    || match key {
                        SourceNamespaceKey::Authored(namespace) => {
                            tcl_syntax::naming::unroot_rooted_key_bytes(namespace.as_bytes())
                                .unwrap_or(namespace.as_bytes())
                                == selected.selected()
                        }
                        _ => false,
                    },
                    |object| object.as_bytes() == selected.selected(),
                )
            });
            let first = candidates.next()?.clone();
            return candidates.next().is_none().then_some(first);
        }
        let path = protocol
            .namespace_address_path(
                tcl_syntax::naming::NativeNameContext::new(current_path),
                input.bytes(),
            )
            .ok()?;
        self.identity_for_variable_path(&path, protocol)
    }

    /// Closed absence of the original candidate table, distinct from absent variable contents.
    pub(super) fn namespace_candidate_absent(&self, name: &str, global: bool) -> bool {
        if !self.namespace_inventory.is_closed() {
            return false;
        }
        let Some(protocol) = self
            .namespace_name_protocol
            .filter(|protocol| !protocol.is_jim084())
        else {
            return false;
        };
        let Some(current) = self
            .namespace_identity
            .as_ref()
            .and_then(SourceNamespaceKey::exact_native_path)
        else {
            return false;
        };
        let root = ByteNamespacePath::root();
        let Some((path, _)) =
            c_variable_parts(protocol, if global { &root } else { current }, name)
        else {
            return false;
        };
        let original = protocol.variable_root_input(name.as_bytes());
        let retained_current = !global
            && original.qualification() != NativeNameQualification::Absolute
            && path == *current;
        !retained_current
            && !self
                .namespace_addressable_identities
                .iter()
                .any(|key| key.exact_native_path() == Some(&path))
    }

    pub(super) fn namespace_place(&self, name: &str, global: bool, observed: bool) -> Place {
        if self.observed_variable_storage_unavailable() {
            return place::unknown_top();
        }
        let Some(current) = self.namespace_identity.as_ref() else {
            return authored_namespace_place(
                name,
                if global { "::" } else { &self.namespace },
                observed,
            );
        };
        if let SourceNamespaceKey::Authored(namespace) = current {
            if let Some(protocol) = self.namespace_name_protocol {
                let identity = if global {
                    self.identity_for_variable_path(&ByteNamespacePath::root(), protocol)
                } else {
                    Some(current.clone())
                };
                return identity.map_or_else(place::unknown_top, |identity| {
                    self.namespace_place_bytes_in_identity(
                        name.as_bytes(),
                        &identity,
                        observed,
                        protocol,
                    )
                });
            }
            return authored_namespace_place(name, if global { "::" } else { namespace }, observed);
        }
        let identity = if global {
            self.identity_for_path(&ByteNamespacePath::root())
        } else {
            Some(current.clone())
        };
        let Some(identity) = identity else {
            return place::unknown_top();
        };
        self.namespace_place_in_identity(name, &identity, observed)
    }

    /// Resolve an original variable operand in a selected exact namespace table.
    pub(crate) fn namespace_place_in_identity(
        &self,
        name: &str,
        namespace: &SourceNamespaceKey,
        observed: bool,
    ) -> Place {
        if self.observed_variable_storage_unavailable() {
            return place::unknown_top();
        }
        let Some(protocol) = self.namespace_name_protocol else {
            return place::unknown_top();
        };
        self.namespace_place_bytes_in_identity(name.as_bytes(), namespace, observed, protocol)
    }
    /// Select an exact runtime namespace root without interpreting a Unicode label.
    pub(super) fn namespace_place_bytes_in_identity(
        &self,
        name: &[u8],
        namespace: &SourceNamespaceKey,
        observed: bool,
        protocol: NativeNameProtocol,
    ) -> Place {
        if self.observed_variable_storage_unavailable() {
            return place::unknown_top();
        }
        let authored_path;
        let current_path = if let Some(path) = namespace.exact_native_path() {
            path
        } else if let SourceNamespaceKey::Authored(scope) = namespace {
            authored_path = if protocol.is_jim084() {
                ByteNamespacePath::root()
            } else {
                let Ok(path) = protocol.namespace_address_path(
                    tcl_syntax::naming::NativeNameContext::root(),
                    scope.as_bytes(),
                ) else {
                    return place::unknown_top();
                };
                path
            };
            &authored_path
        } else {
            return place::unknown_top();
        };
        let selected = protocol.variable_root_input(name);
        let (path, simple) = if protocol.is_jim084() {
            let object;
            let namespace_object = if let Some(value) = self.namespace_objects.get(namespace) {
                value.as_bytes()
            } else if let SourceNamespaceKey::Authored(scope) = namespace {
                // This is explicit authored namespace metadata, not a native object issuer.
                object = tcl_syntax::naming::unroot_rooted_key_bytes(scope.as_bytes())
                    .unwrap_or(scope.as_bytes())
                    .to_vec();
                object.as_slice()
            } else {
                return place::unknown_top();
            };
            let rooted = tcl_syntax::naming::root_unrooted_key_bytes(namespace_object);
            (
                ByteNamespacePath::root(),
                tcl_syntax::naming::jim_global_variable_key_bytes(&rooted, selected.selected())
                    .into(),
            )
        } else {
            match protocol.variable_root_geometry(
                tcl_syntax::naming::NativeNameContext::new(current_path),
                name,
            ) {
                tcl_syntax::naming::NativeVariableRootGeometry::Local(simple) => {
                    (current_path.clone(), simple)
                }
                tcl_syntax::naming::NativeVariableRootGeometry::CNamespace {
                    namespace,
                    simple,
                } => (namespace, simple),
                tcl_syntax::naming::NativeVariableRootGeometry::JimAbsolute(_) => {
                    return place::unknown_top();
                }
            }
        };
        let unqualified_current = !protocol.is_jim084()
            && selected.qualification() != NativeNameQualification::Absolute
            && path == *current_path;
        let identity = if unqualified_current {
            Some(namespace.clone())
        } else {
            self.identity_for_variable_path(&path, protocol)
        };
        let Some(identity) = identity else {
            return place::unknown_top();
        };
        let label = identity.display().unwrap_or_default();
        let mut bound = place::scalar(simple.try_utf8().unwrap_or_default(), label, observed);
        bound.cell = Some(CellIdentity {
            owner: CellOwner::NamespaceIdentity(Box::new(identity)),
            name: simple,
            generation: CellGeneration::Incoming,
            interpreter: self.interpreter.clone(),
            storage_domain: None,
            execution: self.execution,
        });
        bound
    }

    pub(super) fn identity_for_variable_path(
        &self,
        path: &ByteNamespacePath,
        protocol: NativeNameProtocol,
    ) -> Option<SourceNamespaceKey> {
        let mut candidates = self
            .namespace_addressable_identities
            .iter()
            .filter(|identity| {
                if let Some(original) = identity.exact_native_path() {
                    return original == path;
                }
                let SourceNamespaceKey::Authored(scope) = identity else {
                    return false;
                };
                if protocol.is_jim084() {
                    return path.is_root() && scope == "::";
                }
                protocol
                    .namespace_address_path(
                        tcl_syntax::naming::NativeNameContext::root(),
                        scope.as_bytes(),
                    )
                    .is_ok_and(|original| original == *path)
            });
        let first = candidates.next()?.clone();
        candidates.next().is_none().then_some(first)
    }
}

fn c_variable_parts(
    protocol: NativeNameProtocol,
    current: &ByteNamespacePath,
    name: &str,
) -> Option<(ByteNamespacePath, String)> {
    let (namespace, simple) = match protocol.variable_root_geometry(
        tcl_syntax::naming::NativeNameContext::new(current),
        name.as_bytes(),
    ) {
        tcl_syntax::naming::NativeVariableRootGeometry::Local(simple) => (current.clone(), simple),
        tcl_syntax::naming::NativeVariableRootGeometry::CNamespace { namespace, simple } => {
            (namespace, simple)
        }
        tcl_syntax::naming::NativeVariableRootGeometry::JimAbsolute(_) => return None,
    };
    Some((namespace, simple.try_utf8().ok()?.to_owned()))
}

fn authored_static_cell_owner(cell: &CellIdentity) -> Option<&SourceNamespaceKey> {
    match &cell.owner {
        CellOwner::NamespaceIdentity(key) => Some(key),
        CellOwner::RetainedSlot(slot) => match slot.as_ref() {
            tcl_names::variable::RawBindingSlotId::Variable(cell) => {
                authored_static_cell_owner(cell)
            }
            tcl_names::variable::RawBindingSlotId::Callable { .. } => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::var_resolve::VariableFrameKind;
    use tcl_dialect::TclVersion;
    use tcl_names::variable::VariableCellKey;
    use tcl_runtime_api::native_compilation::{NativeInterpreterIdentity, NativeNamespaceContext};

    fn key(token: u64, segments: &[&str]) -> SourceNamespaceKey {
        SourceNamespaceKey::Native(NativeNamespaceContext {
            interpreter: NativeInterpreterIdentity {
                owner: 31,
                interpreter: 7,
            },
            token,
            path: ByteNamespacePath::from_segments(segments.iter().copied()),
        })
    }

    fn world(version: TclVersion, current: SourceNamespaceKey) -> ResolveContext {
        let mut state = ResolveContext::for_namespace(current.display().unwrap());
        state.namespace_cells.closed = true;
        state.namespace_inventory = crate::var_resolve::NamespaceInventoryClosure::Closed;
        state.invocation_dialect = Some(tcl_native_model::InvocationDialect::for_version(version));
        state.retain_namespace_world(
            current,
            [key(1, &[]), key(10, &["a:", "b"]), key(20, &["a", ":b"])],
            Some(NativeNameProtocol::C(version)),
        );
        state
    }

    #[test]
    fn native_namespace_retirement_keeps_equal_display_and_replacement_cells() {
        let selected = key(10, &["a:", "b"]);
        let replacement = key(11, &["a:", "b"]);
        let peer = key(20, &["a", ":b"]);
        let mut state = world(TclVersion::V8_6, selected.clone());
        for namespace in [&selected, &replacement, &peer] {
            let cell = VariableCellKey::Namespace {
                identity: namespace.clone(),
                simple: "x".into(),
            };
            state.constant_values.insert(cell, "KEPT".into());
            state.namespace_identities.insert(namespace.clone());
        }
        state = state.with_namespace_identity(key(1, &[]));
        state.frame_kind = VariableFrameKind::Global;
        crate::variable_bindings::delete_namespace_cells_in_identity(&mut state, &selected, 19);
        assert!(
            !state
                .constant_values
                .contains_key(&VariableCellKey::Namespace {
                    identity: selected,
                    simple: "x".into()
                })
        );
        for namespace in [replacement, peer] {
            assert!(
                state
                    .constant_values
                    .contains_key(&VariableCellKey::Namespace {
                        identity: namespace,
                        simple: "x".into()
                    })
            );
        }
    }
}
