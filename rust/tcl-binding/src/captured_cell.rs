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

//! Receipts for a native operation protecting its selected variable cell.
//!
//! A receipt identifies one reached capture, not a source allocation family.
//! Resetting protected contents preserves that receipt. Retiring its array or
//! namespace makes retirement permanent, even if identical names are recreated.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::var_resolve::{RootContentsKind, VariableProofRelocation};
use tcl_names::place::{CellGeneration, CellOwner, Place, PlaceKind};

/// Identity of one reached, currently active capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CapturedCellLeaseId(u64);

/// Why the original protected cell can no longer receive a store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CapturedCellRetirement {
    /// Its containing array was destroyed.
    Array,
    /// Its namespace variable table was destroyed.
    Namespace,
}

/// Lifetime of the original receiver, independently of current name lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CapturedCellState {
    /// The original cell remains live.
    Live,
    /// Unset cleared protected contents without retiring the original shell.
    ContentsReset,
    /// The original owner was destroyed; later recreation cannot revive it.
    Retired(CapturedCellRetirement),
    /// An unresolved operation or divergent predecessor lost lifetime evidence.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CapturedCellLease {
    receiver: Place,
    state: CapturedCellState,
}

/// Active operation receipts shared by every selected-frame view.
/// Finished receipts are removed; external identities are never compared by name.
/// Every clone of an arena draws receipts from one shared counter, so forks
/// never reuse a receipt and identical analyses issue identical receipts. The
/// counter is an allocator, not arena state.
#[derive(Debug, Clone, Default)]
pub struct CapturedCellArena {
    leases: BTreeMap<CapturedCellLeaseId, CapturedCellLease>,
    issued: Arc<AtomicU64>,
}

impl PartialEq for CapturedCellArena {
    fn eq(&self, other: &Self) -> bool {
        self.leases == other.leases
    }
}

impl Eq for CapturedCellArena {}

impl std::hash::Hash for CapturedCellArena {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.leases.hash(state);
    }
}

impl CapturedCellArena {
    /// Begin a receipt lineage for one analysis entry. Numbering continues
    /// after the receipts it already holds, so it depends only on this state.
    pub(crate) fn start_lineage(&mut self) {
        let held = self.leases.keys().map(|id| id.0).max().unwrap_or(0);
        self.issued = Arc::new(AtomicU64::new(held));
    }

    /// Capture a proved receiver for one reached operation.
    /// The unique receipt does not claim uniqueness of its allocation family.
    pub fn capture(&mut self, receiver: &Place) -> Option<CapturedCellLeaseId> {
        let cell = receiver.cell.as_ref()?;
        if receiver.dynamic
            || receiver.kind == PlaceKind::Unknown
            || cell.generation == CellGeneration::Unknown
            || receiver
                .index
                .as_ref()
                .is_some_and(|index| index.kind != tcl_names::place::IndexKind::Literal)
        {
            return None;
        }
        let id = CapturedCellLeaseId(self.issued.fetch_add(1, Ordering::Relaxed).checked_add(1)?);
        self.leases.insert(
            id,
            CapturedCellLease {
                receiver: receiver.clone(),
                state: CapturedCellState::Live,
            },
        );
        Some(id)
    }

    /// Query the original cell's lifetime, declining a missing receipt.
    #[must_use]
    pub fn state(&self, id: CapturedCellLeaseId) -> CapturedCellState {
        self.leases
            .get(&id)
            .map_or(CapturedCellState::Unknown, |lease| lease.state)
    }

    /// Original physical receiver; no spelling or alias is resolved again.
    #[must_use]
    pub fn receiver(&self, id: CapturedCellLeaseId) -> Option<&Place> {
        self.leases.get(&id).map(|lease| &lease.receiver)
    }

    /// Release on every normal and abrupt completion of the native operation.
    pub fn release(&mut self, id: CapturedCellLeaseId) {
        self.leases.remove(&id);
    }

    /// Preserve member guards after the proved original array lookup is detached.
    /// A recreated root cannot acquire these original operation receipts.
    pub(crate) fn retain_array_members(&mut self, original: &Place, retained: &Place) {
        for lease in self.leases.values_mut() {
            if lease.receiver.cell == original.cell
                && lease.receiver.index.is_some()
                && matches!(
                    lease.state,
                    CapturedCellState::Live | CapturedCellState::ContentsReset
                )
            {
                lease.receiver.cell.clone_from(&retained.cell);
            }
        }
    }

    /// Retiring an array member cannot be undone by a store in its unset callback.
    pub(crate) fn retire_array_member(&mut self, member: &Place) {
        for lease in self.leases.values_mut() {
            if lease.receiver.cell == member.cell && lease.receiver.index == member.index {
                lease.state = CapturedCellState::Retired(CapturedCellRetirement::Array);
            }
        }
    }

    /// Apply a reached destruction before any of its callbacks run.
    pub fn destroy(&mut self, target: &Place, root_kind: Option<RootContentsKind>) {
        for lease in self.leases.values_mut() {
            if matches!(
                lease.state,
                CapturedCellState::Retired(_) | CapturedCellState::Unknown
            ) {
                continue;
            }
            if target.kind == PlaceKind::Unknown {
                if tcl_names::place::overlap(target, &lease.receiver) {
                    lease.state = CapturedCellState::Unknown;
                }
                continue;
            }
            let same_root = target.cell == lease.receiver.cell;
            if !same_root {
                if tcl_names::place::overlap(target, &lease.receiver) {
                    lease.state = CapturedCellState::Unknown;
                }
                continue;
            }
            if let Some(index) = &target.index {
                if index.kind != tcl_names::place::IndexKind::Literal {
                    if lease.receiver.index.is_some() {
                        lease.state = CapturedCellState::Unknown;
                    }
                } else if target.index == lease.receiver.index {
                    lease.state = CapturedCellState::ContentsReset;
                }
            } else if lease.receiver.index.is_some() {
                lease.state = match root_kind {
                    Some(RootContentsKind::Array) => {
                        CapturedCellState::Retired(CapturedCellRetirement::Array)
                    }
                    Some(RootContentsKind::Scalar | RootContentsKind::ConstantScalar(_)) => {
                        CapturedCellState::ContentsReset
                    }
                    None => CapturedCellState::Unknown,
                };
            } else {
                lease.state = CapturedCellState::ContentsReset;
            }
        }
    }

    /// Retire original namespace cells before the namespace's unset callbacks.
    pub fn delete_namespace(&mut self, namespace: &str) {
        for lease in self.leases.values_mut() {
            if lease.state != CapturedCellState::Unknown
                && let Some(CellOwner::Namespace(owner)) =
                    lease.receiver.cell.as_ref().map(|cell| &cell.owner)
                && (owner == namespace || owner.starts_with(&format!("{namespace}::")))
            {
                lease.state = CapturedCellState::Retired(CapturedCellRetirement::Namespace);
            }
        }
    }

    /// Retire cells belonging to the selected original namespace identity.
    /// Membership uses retained component boundaries and interpreter identity;
    /// presentation text cannot retire a different native namespace incarnation.
    pub fn delete_namespace_identity(
        &mut self,
        namespace: &tcl_names::namespace::SourceNamespaceKey,
    ) {
        for lease in self.leases.values_mut() {
            if lease.state != CapturedCellState::Unknown
                && crate::var_resolve::cell_key(&lease.receiver).is_in_namespace(namespace)
            {
                lease.state = CapturedCellState::Retired(CapturedCellRetirement::Namespace);
            }
        }
    }

    /// Retire cells when their retained original namespace tables are released.
    /// The caller supplies the exact incarnations selected at deletion, after
    /// any active frames have released them. Same-path replacements and later
    /// descendants are not members of this retirement receipt.
    pub fn delete_namespace_incarnations(
        &mut self,
        namespaces: &tcl_names::variable::VariableNamespaceSet,
    ) {
        for lease in self.leases.values_mut() {
            if matches!(
                lease.state,
                CapturedCellState::Live | CapturedCellState::ContentsReset
            ) && let Some(CellOwner::NamespaceIdentity(owner)) =
                lease.receiver.cell.as_ref().map(|cell| &cell.owner)
                && namespaces.contains(owner.as_ref())
            {
                lease.state = CapturedCellState::Retired(CapturedCellRetirement::Namespace);
            }
        }
    }

    /// Unknown code may destroy an owner; a later same-name store cannot repair it.
    pub fn widen(&mut self) {
        for lease in self.leases.values_mut() {
            if !matches!(lease.state, CapturedCellState::Retired(_)) {
                lease.state = CapturedCellState::Unknown;
            }
        }
    }

    /// Join receipts without identifying independent captures of the same family.
    pub fn join(&mut self, other: &Self) {
        // Receipts from another counter are distinct captures even when equal.
        let shared = Arc::ptr_eq(&self.issued, &other.issued);
        for (id, lease) in &mut self.leases {
            if !shared || other.leases.get(id) != Some(lease) {
                lease.state = CapturedCellState::Unknown;
            }
        }
        for (id, lease) in &other.leases {
            if !self.leases.contains_key(id) {
                let mut absent = lease.clone();
                absent.state = CapturedCellState::Unknown;
                self.leases.insert(*id, absent);
            }
        }
    }

    /// Relocate physical dependencies while preserving reached capture identities.
    #[must_use]
    pub fn relocated(&self, relocation: &VariableProofRelocation) -> Self {
        Self {
            leases: self
                .leases
                .iter()
                .map(|(id, lease)| {
                    (
                        *id,
                        CapturedCellLease {
                            receiver: relocation.place(&lease.receiver),
                            state: lease.state,
                        },
                    )
                })
                .collect(),
            issued: Arc::clone(&self.issued),
        }
    }
}
