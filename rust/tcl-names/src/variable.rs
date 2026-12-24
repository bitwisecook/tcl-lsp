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

//! Domain-separated variable storage keys, the activation frames and
//! allocations that own them, and compatibility-only text queries.

use crate::command::{AllocationIncarnation, CommandAllocationSite};
use crate::namespace::SourceNamespaceKey;
use crate::place::CellIdentity;
use rustc_hash::{FxHashMap, FxHashSet};
use std::{
    borrow::Cow,
    hash::Hash,
    ops::{Deref, DerefMut},
    sync::Arc,
};
use tcl_core_types::NameBytes;

/// Namespace membership for diagnostics, keeping authored scope advice separate
/// from a retained namespace owner. This supplies no contents or execution fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariableNamespaceMembership<'a> {
    /// Original namespace incarnation and component geometry.
    Retained(&'a SourceNamespaceKey),
    /// Explicit symbolic namespace scope; never a native namespace token.
    Authored(&'a str),
}

/// Exact variable storage address. A written string cannot impersonate a
/// retained namespace slot, even when its text equals a diagnostic label.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VariableCellKey {
    /// Compatibility storage key from an authored symbolic frame.
    Authored(String),
    /// Original namespace table and already selected simple variable name.
    Namespace {
        /// Retained namespace incarnation and component boundaries.
        identity: SourceNamespaceKey,
        /// Selected variable-table key, without written-name reinterpretation.
        simple: NameBytes,
    },
    /// Cell in an actual source-proved activation.
    Activation {
        /// Original activation identity.
        identity: String,
        /// Selected local key.
        simple: NameBytes,
    },
    /// Cell in an explicitly selected foreign stack frame.
    SelectedFrame {
        /// Original validated selector.
        selector: tcl_registry::FrameLevel,
        /// Selected cell key.
        simple: NameBytes,
    },
    /// Cell in an actual object instance storage table.
    Instance {
        /// Original instance identity.
        identity: String,
        /// Selected variable key.
        simple: NameBytes,
    },
    /// Cell belonging to an actual bounded object allocation.
    AllocatedInstance {
        /// Original allocation identity.
        allocation: Box<SourceObjectAllocation>,
        /// Selected member key.
        simple: NameBytes,
    },
    /// Actual retained raw wrapper or callable-owned static allocation.
    RetainedSlot(Box<RawBindingSlotId>),
    /// A particular physical lifetime of an otherwise identical storage slot.
    Lifetime {
        /// Reached operation which replaced the previous lifetime.
        source: u32,
        /// Original typed cell slot.
        cell: Box<VariableCellKey>,
    },
    /// An original array member distinct from the array's root slot.
    Element {
        /// Original typed array root.
        cell: Box<VariableCellKey>,
        /// Exact selected element name.
        index: NameBytes,
    },
}

/// An original incoming root-global address, retaining any element key.
/// This supplies no bound-variable, incoming-value or successful-read fact.
pub struct IncomingRootGlobalCell<'a> {
    cell: &'a VariableCellKey,
    name: &'a NameBytes,
}

impl IncomingRootGlobalCell<'_> {
    #[must_use]
    pub const fn name(&self) -> &NameBytes {
        self.name
    }

    #[must_use]
    pub const fn is_element(&self) -> bool {
        matches!(self.cell, VariableCellKey::Element { .. })
    }
}

// A diagnostic label is never accepted as a retained byte key.
fn byte_label(name: &NameBytes) -> String {
    name.try_utf8()
        .map_or_else(|_| format!("{name:?}"), str::to_owned)
}

impl VariableCellKey {
    /// Select an incoming global only in its retained native entry's root.
    /// Elements keep their own cell identity; recreated lifetimes and symbolic
    /// or foreign storage never acquire incoming provenance from their labels.
    #[must_use]
    pub fn incoming_root_global(
        &self,
        entry: &tcl_runtime_api::NativeCompilationEntry,
    ) -> Option<IncomingRootGlobalCell<'_>> {
        if !entry.closed {
            return None;
        }
        let mut root = self;
        while let Self::Element { cell, .. } = root {
            root = cell;
        }
        let Self::Namespace { identity, simple } = root else {
            return None;
        };
        identity
            .is_native_root_in_entry(entry)
            .then_some(IncomingRootGlobalCell {
                cell: self,
                name: simple,
            })
    }

    /// Tcl can update its root error cells during error presentation without
    /// a represented source store. Their reads are ineligible for forwarding.
    #[must_use]
    pub fn is_native_error_storage(&self, dialect: tcl_native_model::InvocationDialect) -> bool {
        let Some(storage) = tcl_registry::special_vars::native_error_storage(dialect) else {
            return false;
        };
        match self.root() {
            Self::Authored(name) => storage
                .iter()
                .any(|variable| name == variable.global_name() || name == variable.simple_name()),
            Self::Namespace { identity, simple } if identity.is_root() => storage
                .iter()
                .any(|variable| simple.as_bytes() == variable.simple_name().as_bytes()),
            _ => false,
        }
    }

    /// Compatibility spelling only; never a lookup or equality proof.
    #[must_use]
    pub fn compatibility_name(&self) -> String {
        match self {
            Self::Authored(name) => name.clone(),
            Self::Namespace { identity, simple } => match identity {
                SourceNamespaceKey::Authored(namespace) if namespace == "::" => byte_label(simple),
                SourceNamespaceKey::Authored(namespace) => {
                    tcl_syntax::naming::rooted_member_key(namespace, &byte_label(simple))
                }
                _ => tcl_syntax::naming::rooted_member_key(
                    &format!("{identity:?}"),
                    &byte_label(simple),
                ),
            },
            Self::Activation { identity, simple } => {
                format!(
                    "@frame:{}:{identity}:{}",
                    identity.len(),
                    byte_label(simple)
                )
            }
            Self::SelectedFrame { selector, simple } => {
                format!("@selected:{selector:?}:{}", byte_label(simple))
            }
            Self::Instance { identity, simple } => {
                format!(
                    "@instance:{}:{identity}:{}",
                    identity.len(),
                    byte_label(simple)
                )
            }
            Self::AllocatedInstance { allocation, simple } => {
                format!("{allocation:?}:{}", byte_label(simple))
            }
            Self::RetainedSlot(slot) => format!("{slot:?}"),
            Self::Lifetime { source, cell } => {
                format!("@lifetime:{source}:{}", cell.compatibility_name())
            }
            Self::Element { cell, index } => {
                format!("{}({})", cell.compatibility_name(), byte_label(index))
            }
        }
    }
    /// The name as the script spells it, for messages and for facts keyed by
    /// source spelling. A local's activation and lifetime are storage identity,
    /// not part of its name; every other cell keeps
    /// [`Self::compatibility_name`].
    #[must_use]
    pub fn written_name(&self) -> String {
        match self {
            Self::Activation { simple, .. } => byte_label(simple),
            Self::Lifetime { cell, .. } if matches!(cell.root(), Self::Activation { .. }) => {
                cell.written_name()
            }
            Self::Element { cell, index } => {
                format!("{}({})", cell.written_name(), byte_label(index))
            }
            _ => self.compatibility_name(),
        }
    }
    /// Symbolic authored key, excluding every native or allocated slot.
    #[must_use]
    pub fn authored_spelling(&self) -> Option<&str> {
        if let Self::Authored(name) = self {
            Some(name)
        } else {
            None
        }
    }
    /// Actual local activation owner, including retained wrappers and members.
    /// Namespace tables and authored reporting labels never supply an activation.
    #[must_use]
    pub fn activation_identity(&self) -> Option<&str> {
        // Implementation contract: naming.variable.invocation-caller-ssa-frame
        // docs/design/analysis/name-resolution-proofs/variable-invocation-caller-ssa-frame.md
        fn in_owner(owner: &crate::place::CellOwner) -> Option<&str> {
            match owner {
                crate::place::CellOwner::Activation(identity) => Some(identity),
                crate::place::CellOwner::RetainedSlot(slot) => match slot.as_ref() {
                    RawBindingSlotId::Variable(cell) => in_owner(&cell.owner),
                    RawBindingSlotId::Callable { .. } => None,
                },
                _ => None,
            }
        }
        match self.root() {
            Self::Activation { identity, .. } => Some(identity),
            Self::RetainedSlot(slot) => match slot.as_ref() {
                RawBindingSlotId::Variable(cell) => in_owner(&cell.owner),
                RawBindingSlotId::Callable { .. } => None,
            },
            _ => None,
        }
    }

    /// Root slot, excluding element and lifetime wrappers.
    #[must_use]
    pub fn root(&self) -> &Self {
        match self {
            Self::Lifetime { cell, .. } | Self::Element { cell, .. } => cell.root(),
            key => key,
        }
    }
    /// Whether this address is an array member of the exact original root.
    #[must_use]
    pub fn is_member_of(&self, root: &Self) -> bool {
        match (self, root) {
            (Self::Element { cell, .. }, root) => cell.as_ref() == root,
            (
                Self::Lifetime { source, cell },
                Self::Lifetime {
                    source: root_source,
                    cell: root_cell,
                },
            ) if source == root_source => cell.is_member_of(root_cell),
            _ => false,
        }
    }
    /// Exact namespace membership; rendered text cannot select native slots.
    #[must_use]
    pub fn is_in_namespace(&self, namespace: &SourceNamespaceKey) -> bool {
        match (self.root(), namespace) {
            (Self::Namespace { identity, .. }, namespace) => {
                namespace_contains(namespace, identity)
            }
            (Self::Authored(name), SourceNamespaceKey::Authored(namespace)) => {
                let root = name.as_str();
                if namespace == "::" {
                    tcl_syntax::naming::is_absolute(root)
                } else {
                    root.strip_prefix(namespace)
                        .is_some_and(tcl_syntax::naming::is_absolute)
                }
            }
            (Self::RetainedSlot(slot), namespace) => match slot.as_ref() {
                RawBindingSlotId::Variable(cell) => match &cell.owner {
                    crate::place::CellOwner::NamespaceIdentity(owner) => {
                        namespace_contains(namespace, owner)
                    }
                    crate::place::CellOwner::Namespace(owner) => {
                        namespace_contains(namespace, &SourceNamespaceKey::authored(owner))
                    }
                    _ => false,
                },
                RawBindingSlotId::Callable { .. } => false,
            },
            _ => false,
        }
    }
    /// Exact containing namespace incarnation, independent of element and lifetime wrappers.
    #[must_use]
    pub fn namespace_identity(&self) -> Option<&SourceNamespaceKey> {
        match self.root() {
            Self::Namespace { identity, .. } => Some(identity),
            Self::RetainedSlot(slot) => match slot.as_ref() {
                RawBindingSlotId::Variable(cell) => match &cell.owner {
                    crate::place::CellOwner::NamespaceIdentity(identity) => Some(identity),
                    _ => None,
                },
                RawBindingSlotId::Callable { .. } => None,
            },
            _ => None,
        }
    }
    /// Structural namespace visibility for diagnostics. Only an authored key
    /// uses compatibility naming rules; native labels are never decoded.
    #[must_use]
    pub fn namespace_membership_for_advice(&self) -> Option<VariableNamespaceMembership<'_>> {
        if let Some(namespace) = self.namespace_identity() {
            return Some(match namespace {
                SourceNamespaceKey::Authored(scope) => VariableNamespaceMembership::Authored(scope),
                _ => VariableNamespaceMembership::Retained(namespace),
            });
        }
        match self.root() {
            Self::Authored(name) if tcl_syntax::naming::is_qualified(name.as_bytes()) => {
                let (namespace, _) = tcl_syntax::naming::key_holder_and_tail(name);
                Some(VariableNamespaceMembership::Authored(namespace))
            }
            Self::RetainedSlot(slot) => match slot.as_ref() {
                RawBindingSlotId::Variable(cell) => match &cell.owner {
                    crate::place::CellOwner::Namespace(scope) => {
                        Some(VariableNamespaceMembership::Authored(scope))
                    }
                    _ => None,
                },
                RawBindingSlotId::Callable { .. } => None,
            },
            _ => None,
        }
    }

    /// Exact retired table; authored namespace retirement remains a symbolic tree query.
    #[must_use]
    pub fn is_owned_by_namespace(&self, namespace: &SourceNamespaceKey) -> bool {
        match namespace {
            SourceNamespaceKey::Authored(_) => self.is_in_namespace(namespace),
            _ => self.namespace_identity() == Some(namespace),
        }
    }
    /// Whether this slot belongs to a namespace table, without parsing a native label.
    #[must_use]
    pub fn is_namespace_storage(&self) -> bool {
        match self.root() {
            Self::Namespace { .. } => true,
            Self::Authored(name) => tcl_syntax::naming::is_absolute(name),
            Self::RetainedSlot(slot) => {
                matches!(slot.as_ref(), RawBindingSlotId::Variable(cell) if matches!(cell.owner, crate::place::CellOwner::Namespace(_) | crate::place::CellOwner::NamespaceIdentity(_)))
            }
            _ => false,
        }
    }
    /// Select an array element without modifying its root identity.
    #[must_use]
    pub fn with_index(self, index: impl Into<NameBytes>) -> Self {
        Self::Element {
            cell: Box::new(self),
            index: index.into(),
        }
    }
    /// Retain a replaced lifetime without encoding its identity as text.
    #[must_use]
    pub fn with_lifetime(self, source: u32) -> Self {
        Self::Lifetime {
            source,
            cell: Box::new(self),
        }
    }
}
impl From<String> for VariableCellKey {
    fn from(name: String) -> Self {
        Self::Authored(name)
    }
}
impl From<&str> for VariableCellKey {
    fn from(name: &str) -> Self {
        Self::Authored(name.to_owned())
    }
}
impl From<&String> for VariableCellKey {
    fn from(name: &String) -> Self {
        name.as_str().into()
    }
}
impl std::fmt::Display for VariableCellKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.compatibility_name())
    }
}

/// Domain-aware query; text addresses only the authored domain.
pub trait VariableCellKeyQuery {
    /// Retain an exact key or construct an authored query.
    fn variable_cell_key(&self) -> Cow<'_, VariableCellKey>;
}
impl VariableCellKeyQuery for VariableCellKey {
    fn variable_cell_key(&self) -> Cow<'_, Self> {
        Cow::Borrowed(self)
    }
}
impl VariableCellKeyQuery for str {
    fn variable_cell_key(&self) -> Cow<'_, VariableCellKey> {
        Cow::Owned(self.into())
    }
}
impl VariableCellKeyQuery for String {
    fn variable_cell_key(&self) -> Cow<'_, VariableCellKey> {
        self.as_str().variable_cell_key()
    }
}
impl<T: VariableCellKeyQuery + ?Sized> VariableCellKeyQuery for &T {
    fn variable_cell_key(&self) -> Cow<'_, VariableCellKey> {
        (*self).variable_cell_key()
    }
}

/// Mutable cell facts keyed by exact storage identity. String queries select
/// only authored facts; they cannot find or overwrite native namespace facts.
///
/// Shared copy-on-write: flow states clone these per program point, and most
/// clones are never written, so a clone shares the table until it changes. A
/// large table is split by key hash into shared buckets, so a write copies one
/// bucket and two tables derived from one another share the rest.
#[derive(Debug, Clone)]
pub struct VariableCellTable<V>(Arc<Cells<V>>);

type CellMap<V> = FxHashMap<VariableCellKey, V>;

const BUCKET_BITS: u32 = 6;
const BUCKETS: usize = 1 << BUCKET_BITS;
const SPLIT_AT: usize = 2 * BUCKETS;

#[derive(Debug, Clone)]
enum Cells<V> {
    Flat(CellMap<V>),
    Split(Box<[Arc<CellMap<V>>; BUCKETS]>),
}

std::thread_local! {
    static CELL_TABLE_WORK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn record_work(entries: usize) {
    CELL_TABLE_WORK.with(|work| {
        work.set(
            work.get()
                .saturating_add(u64::try_from(entries).unwrap_or(u64::MAX)),
        );
    });
}

/// Entries this thread's [`VariableCellTable`]s have copied or walked so far: a
/// measure of variable-state work that does not depend on the host.
#[must_use]
pub fn cell_table_work() -> u64 {
    CELL_TABLE_WORK.with(std::cell::Cell::get)
}

fn private_map<V: Clone>(map: &mut Arc<CellMap<V>>) -> &mut CellMap<V> {
    if Arc::get_mut(map).is_none() {
        record_work(map.len());
    }
    Arc::make_mut(map)
}

fn bucket_of(key: &VariableCellKey) -> usize {
    use std::hash::BuildHasher;
    // The maps within a bucket read the low and the top bits of this hash.
    usize::try_from(rustc_hash::FxBuildHasher.hash_one(key) >> 32).unwrap_or_default()
        & (BUCKETS - 1)
}

impl<V> Cells<V> {
    fn get(&self, key: &VariableCellKey) -> Option<&V> {
        match self {
            Self::Flat(map) => map.get(key),
            Self::Split(buckets) => buckets[bucket_of(key)].get(key),
        }
    }
    fn len(&self) -> usize {
        match self {
            Self::Flat(map) => map.len(),
            Self::Split(buckets) => buckets.iter().map(|bucket| bucket.len()).sum(),
        }
    }
    fn buckets(&self) -> &[Arc<CellMap<V>>] {
        match self {
            Self::Flat(_) => &[],
            Self::Split(buckets) => &buckets[..],
        }
    }
}

impl<V: Clone> Cells<V> {
    fn map_for(&mut self, key: &VariableCellKey) -> &mut CellMap<V> {
        if let Self::Flat(map) = self
            && map.len() >= SPLIT_AT
        {
            let mut buckets: [CellMap<V>; BUCKETS] = std::array::from_fn(|_| CellMap::default());
            for (key, value) in map.drain() {
                buckets[bucket_of(&key)].insert(key, value);
            }
            *self = Self::Split(Box::new(buckets.map(Arc::new)));
        }
        match self {
            Self::Flat(map) => map,
            Self::Split(buckets) => private_map(&mut buckets[bucket_of(key)]),
        }
    }
    fn existing_map_for(&mut self, key: &VariableCellKey) -> &mut CellMap<V> {
        match self {
            Self::Flat(map) => map,
            Self::Split(buckets) => private_map(&mut buckets[bucket_of(key)]),
        }
    }
}

impl<V: PartialEq> PartialEq for Cells<V> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Flat(left), Self::Flat(right)) => {
                record_work(left.len());
                left == right
            }
            (Self::Split(left), Self::Split(right)) => {
                left.iter().zip(right.iter()).all(|(left, right)| {
                    Arc::ptr_eq(left, right) || {
                        record_work(left.len());
                        left == right
                    }
                })
            }
            _ => {
                self.len() == other.len()
                    && Iter::new(self, None).all(|(key, value)| other.get(key) == Some(value))
            }
        }
    }
}

impl<V: PartialEq> PartialEq for VariableCellTable<V> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}
impl<V: Eq> Eq for VariableCellTable<V> {}
impl<V> Default for VariableCellTable<V> {
    fn default() -> Self {
        Self(Arc::new(Cells::Flat(CellMap::default())))
    }
}
impl<V: Clone> VariableCellTable<V> {
    /// Mutate one exact domain-separated cell.
    pub fn get_mut<Q: VariableCellKeyQuery + ?Sized>(&mut self, key: &Q) -> Option<&mut V> {
        let key = key.variable_cell_key();
        self.0.get(key.as_ref())?;
        self.cells_mut()
            .existing_map_for(key.as_ref())
            .get_mut(key.as_ref())
    }
    /// Publish facts for an exact cell or an explicitly authored string key.
    pub fn insert(&mut self, key: impl Into<VariableCellKey>, value: V) -> Option<V> {
        let key = key.into();
        self.cells_mut().map_for(&key).insert(key, value)
    }
    /// Remove facts for only the selected domain.
    pub fn remove<Q: VariableCellKeyQuery + ?Sized>(&mut self, key: &Q) -> Option<V> {
        let key = key.variable_cell_key();
        self.0.get(key.as_ref())?;
        self.cells_mut()
            .existing_map_for(key.as_ref())
            .remove(key.as_ref())
    }
    /// Select an exact slot for incremental fact publication.
    pub fn entry(
        &mut self,
        key: impl Into<VariableCellKey>,
    ) -> std::collections::hash_map::Entry<'_, VariableCellKey, V> {
        let key = key.into();
        self.cells_mut().map_for(&key).entry(key)
    }
    /// Keep the entries `keep` accepts, copying shared storage only where an
    /// entry actually goes: a join of two states that agree is then free.
    /// `keep` sees each entry once.
    pub fn retain_where(&mut self, keep: impl FnMut(&VariableCellKey, &V) -> bool) {
        self.retain_outside(None, keep);
    }
    /// [`Self::retain_where`]: shared storage is copied only where an entry goes.
    pub fn retain(&mut self, keep: impl FnMut(&VariableCellKey, &V) -> bool) {
        self.retain_outside(None, keep);
    }
    /// [`Self::retain_where`], keeping without asking every entry in storage
    /// `other` shares with this table.
    pub fn retain_unshared(
        &mut self,
        other: &Self,
        keep: impl FnMut(&VariableCellKey, &V) -> bool,
    ) {
        if !self.shares(other) {
            self.retain_outside(Some(other), keep);
        }
    }
    fn retain_outside(
        &mut self,
        other: Option<&Self>,
        mut keep: impl FnMut(&VariableCellKey, &V) -> bool,
    ) {
        let mut dropping = Vec::new();
        let mut walk = |index: usize, map: &CellMap<V>| {
            record_work(map.len());
            dropping.extend(
                map.iter()
                    .filter(|(key, value)| !keep(key, value))
                    .map(|(key, _)| (index, key.clone())),
            );
        };
        match &*self.0 {
            Cells::Flat(map) => walk(0, map),
            Cells::Split(buckets) => {
                let theirs = other.map_or(&[][..], |other| other.0.buckets());
                for (index, bucket) in buckets.iter().enumerate() {
                    if !theirs
                        .get(index)
                        .is_some_and(|theirs| Arc::ptr_eq(theirs, bucket))
                    {
                        walk(index, bucket);
                    }
                }
            }
        }
        if dropping.is_empty() {
            return;
        }
        match self.cells_mut() {
            Cells::Flat(map) => {
                for (_, key) in &dropping {
                    map.remove(key);
                }
            }
            Cells::Split(buckets) => {
                for (index, key) in &dropping {
                    private_map(&mut buckets[*index]).remove(key);
                }
            }
        }
    }
    /// Keep and rewrite entries in place, always on a private copy.
    pub fn retain_mut(&mut self, mut keep: impl FnMut(&VariableCellKey, &mut V) -> bool) {
        match self.cells_mut() {
            Cells::Flat(map) => map.retain(keep),
            Cells::Split(buckets) => {
                for bucket in buckets.iter_mut() {
                    private_map(bucket).retain(&mut keep);
                }
            }
        }
    }
    /// Every entry, mutable, on a private copy.
    pub fn iter_mut(&mut self) -> IterMut<'_, V> {
        match self.cells_mut() {
            Cells::Flat(map) => IterMut {
                current: Some(map.iter_mut()),
                rest: [].iter_mut(),
            },
            Cells::Split(buckets) => IterMut {
                current: None,
                rest: buckets.iter_mut(),
            },
        }
    }
    /// Give every cell `value`, copying shared storage only where one differs.
    pub fn fill(&mut self, value: &V)
    where
        V: PartialEq,
    {
        let differs = |map: &CellMap<V>| {
            record_work(map.len());
            map.values().any(|held| held != value)
        };
        let differing: Vec<usize> = match &*self.0 {
            Cells::Flat(map) => (0..usize::from(differs(map))).collect(),
            Cells::Split(buckets) => (0..BUCKETS)
                .filter(|&index| differs(&buckets[index]))
                .collect(),
        };
        if differing.is_empty() {
            return;
        }
        let set = |map: &mut CellMap<V>| {
            for held in map.values_mut() {
                held.clone_from(value);
            }
        };
        match self.cells_mut() {
            Cells::Flat(map) => set(map),
            Cells::Split(buckets) => {
                for index in differing {
                    set(private_map(&mut buckets[index]));
                }
            }
        }
    }
    /// Every value, mutable, on a private copy.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.iter_mut().map(|(_, value)| value)
    }
}
impl<V: Clone> VariableCellTable<V> {
    fn cells_mut(&mut self) -> &mut Cells<V> {
        if Arc::get_mut(&mut self.0).is_none() {
            record_work(match &*self.0 {
                Cells::Flat(map) => map.len(),
                Cells::Split(_) => BUCKETS,
            });
        }
        Arc::make_mut(&mut self.0)
    }
}
impl<V> VariableCellTable<V> {
    /// Whether both tables are one shared allocation, so they agree on
    /// every cell without comparing any.
    #[must_use]
    pub fn shares(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    /// Query one exact domain-separated cell.
    pub fn get<Q: VariableCellKeyQuery + ?Sized>(&self, key: &Q) -> Option<&V> {
        self.0.get(key.variable_cell_key().as_ref())
    }
    /// Whether this domain-separated cell is present.
    pub fn contains_key<Q: VariableCellKeyQuery + ?Sized>(&self, key: &Q) -> bool {
        self.get(key).is_some()
    }
    /// The number of cells.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Whether no cell is present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Remove every cell.
    pub fn clear(&mut self) {
        if !self.is_empty() {
            *self = Self::default();
        }
    }
    /// Every entry, in no particular order.
    #[must_use]
    pub fn iter(&self) -> Iter<'_, V> {
        Iter::new(&self.0, None)
    }
    /// The entries of this table outside any storage it shares with `other`.
    /// Where the two share storage they hold the same entries, so a join that
    /// leaves agreeing entries alone need visit only these.
    #[must_use]
    pub fn unshared_entries<'a>(&'a self, other: &'a Self) -> Iter<'a, V> {
        if self.shares(other) {
            return Iter::empty();
        }
        Iter::new(&self.0, Some(other.0.buckets()))
    }
    /// Every key, in no particular order.
    pub fn keys(&self) -> impl Iterator<Item = &VariableCellKey> {
        self.iter().map(|(key, _)| key)
    }
    /// Every value, in no particular order.
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, value)| value)
    }
}

/// Borrowed entries of a [`VariableCellTable`].
#[derive(Debug, Clone)]
pub struct Iter<'a, V> {
    current: Option<std::collections::hash_map::Iter<'a, VariableCellKey, V>>,
    rest: std::iter::Enumerate<std::slice::Iter<'a, Arc<CellMap<V>>>>,
    skip_shared_with: Option<&'a [Arc<CellMap<V>>]>,
}
impl<'a, V> Iter<'a, V> {
    fn new(cells: &'a Cells<V>, skip_shared_with: Option<&'a [Arc<CellMap<V>>]>) -> Self {
        match cells {
            Cells::Flat(map) => {
                record_work(map.len());
                Self {
                    current: Some(map.iter()),
                    rest: [].iter().enumerate(),
                    skip_shared_with: None,
                }
            }
            Cells::Split(buckets) => Self {
                current: None,
                rest: buckets.iter().enumerate(),
                skip_shared_with,
            },
        }
    }
    fn empty() -> Self {
        Self {
            current: None,
            rest: [].iter().enumerate(),
            skip_shared_with: None,
        }
    }
}
impl<'a, V> Iterator for Iter<'a, V> {
    type Item = (&'a VariableCellKey, &'a V);
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(entry) = self.current.as_mut().and_then(Iterator::next) {
                return Some(entry);
            }
            let (index, bucket) = self.rest.next()?;
            if self
                .skip_shared_with
                .and_then(|other| other.get(index))
                .is_some_and(|theirs| Arc::ptr_eq(theirs, bucket))
            {
                continue;
            }
            record_work(bucket.len());
            self.current = Some(bucket.iter());
        }
    }
}

/// Mutable entries of a [`VariableCellTable`], each bucket copied when shared.
#[derive(Debug)]
pub struct IterMut<'a, V> {
    current: Option<std::collections::hash_map::IterMut<'a, VariableCellKey, V>>,
    rest: std::slice::IterMut<'a, Arc<CellMap<V>>>,
}
impl<'a, V: Clone> Iterator for IterMut<'a, V> {
    type Item = (&'a VariableCellKey, &'a mut V);
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(entry) = self.current.as_mut().and_then(Iterator::next) {
                return Some(entry);
            }
            self.current = Some(private_map(self.rest.next()?).iter_mut());
        }
    }
}

impl<V: Clone, K: Into<VariableCellKey>> FromIterator<(K, V)> for VariableCellTable<V> {
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        let mut table = Self::default();
        table.extend(iter);
        table
    }
}
impl<V: Clone, K: Into<VariableCellKey>> Extend<(K, V)> for VariableCellTable<V> {
    fn extend<T: IntoIterator<Item = (K, V)>>(&mut self, iter: T) {
        for (key, value) in iter {
            self.insert(key, value);
        }
    }
}
impl<'a, V> IntoIterator for &'a VariableCellTable<V> {
    type Item = (&'a VariableCellKey, &'a V);
    type IntoIter = Iter<'a, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<'a, V: Clone> IntoIterator for &'a mut VariableCellTable<V> {
    type Item = (&'a VariableCellKey, &'a mut V);
    type IntoIter = IterMut<'a, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
impl<V: Clone> IntoIterator for VariableCellTable<V> {
    type Item = (VariableCellKey, V);
    type IntoIter = std::iter::Flatten<std::vec::IntoIter<CellMap<V>>>;
    fn into_iter(self) -> Self::IntoIter {
        let maps = match Arc::unwrap_or_clone(self.0) {
            Cells::Flat(map) => vec![map],
            Cells::Split(buckets) => buckets.into_iter().map(Arc::unwrap_or_clone).collect(),
        };
        maps.into_iter().flatten()
    }
}

/// Exact cell inventory with authored-only string queries.
///
/// Shared copy-on-write, like [`VariableCellTable`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VariableCellSet(VariableCellTable<()>);
impl VariableCellSet {
    /// Test membership in only the selected key domain.
    pub fn contains<Q: VariableCellKeyQuery + ?Sized>(&self, key: &Q) -> bool {
        self.0.contains_key(key)
    }
    /// Retain one exact cell slot.
    pub fn insert(&mut self, key: impl Into<VariableCellKey>) -> bool {
        let key = key.into();
        !self.0.contains_key(&key) && self.0.insert(key, ()).is_none()
    }
    /// Retire one exact cell slot.
    pub fn remove<Q: VariableCellKeyQuery + ?Sized>(&mut self, key: &Q) -> bool {
        self.0.remove(key).is_some()
    }
    /// Keep the slots `keep` accepts, copying shared storage only where one goes.
    pub fn retain(&mut self, mut keep: impl FnMut(&VariableCellKey) -> bool) {
        self.0.retain(|key, ()| keep(key));
    }
    /// Keep only the slots `other` holds too.
    pub fn keep_common(&mut self, other: &Self) {
        self.0
            .retain_unshared(&other.0, |key, ()| other.contains(key));
    }
    /// The slots only this set holds, skipping storage it shares with `other`.
    pub fn difference<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a VariableCellKey> {
        self.0
            .unshared_entries(&other.0)
            .map(|(key, ())| key)
            .filter(|key| !other.contains(*key))
    }
    /// Every slot, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = &VariableCellKey> {
        self.0.keys()
    }
    /// The number of slots.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Whether no slot is present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Remove every slot.
    pub fn clear(&mut self) {
        self.0.clear();
    }
}
impl<K: Into<VariableCellKey>> FromIterator<K> for VariableCellSet {
    fn from_iter<T: IntoIterator<Item = K>>(iter: T) -> Self {
        let mut set = Self::default();
        set.extend(iter);
        set
    }
}
impl<K: Into<VariableCellKey>> Extend<K> for VariableCellSet {
    fn extend<T: IntoIterator<Item = K>>(&mut self, iter: T) {
        for key in iter {
            self.insert(key);
        }
    }
}
impl<K: Into<VariableCellKey>, const N: usize> From<[K; N]> for VariableCellSet {
    fn from(items: [K; N]) -> Self {
        items.into_iter().collect()
    }
}
impl<'a> IntoIterator for &'a VariableCellSet {
    type Item = &'a VariableCellKey;
    type IntoIter = SetIter<'a>;
    fn into_iter(self) -> Self::IntoIter {
        SetIter(self.0.iter())
    }
}
impl IntoIterator for VariableCellSet {
    type Item = VariableCellKey;
    type IntoIter = std::vec::IntoIter<VariableCellKey>;
    fn into_iter(self) -> Self::IntoIter {
        let keys: Vec<_> = self.0.into_iter().map(|(key, ())| key).collect();
        keys.into_iter()
    }
}

/// Borrowed slots of a [`VariableCellSet`].
#[derive(Debug, Clone)]
pub struct SetIter<'a>(Iter<'a, ()>);
impl<'a> Iterator for SetIter<'a> {
    type Item = &'a VariableCellKey;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(key, ())| key)
    }
}

/// Whether an original namespace table lies under an exact selected parent.
/// Native descendants must belong to the same interpreter; equality retains incarnation.
#[must_use]
pub fn namespace_contains(parent: &SourceNamespaceKey, child: &SourceNamespaceKey) -> bool {
    if parent == child {
        return true;
    }
    match (parent, child) {
        (SourceNamespaceKey::Authored(parent), SourceNamespaceKey::Authored(child)) => {
            parent == "::" || child.starts_with(&format!("{parent}::"))
        }
        (SourceNamespaceKey::Native(parent), SourceNamespaceKey::Native(child))
            if parent.interpreter != child.interpreter =>
        {
            false
        }
        _ => match (parent.exact_native_path(), child.exact_native_path()) {
            (Some(parent), Some(child)) => {
                child.as_segments().len() > parent.as_segments().len()
                    && child.as_segments().starts_with(parent.as_segments())
            }
            _ => false,
        },
    }
}

fn hash_unordered<I: IntoIterator<Item = T>, T: Hash, H: std::hash::Hasher>(
    items: I,
    state: &mut H,
) {
    use std::hash::Hasher;
    let mut hashes: Vec<_> = items
        .into_iter()
        .map(|item| {
            let mut item_state = std::collections::hash_map::DefaultHasher::new();
            item.hash(&mut item_state);
            item_state.finish()
        })
        .collect();
    hashes.sort_unstable();
    hashes.hash(state);
}
impl<V: Hash> Hash for VariableCellTable<V> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        hash_unordered(self.iter(), state);
    }
}
impl Hash for VariableCellSet {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        hash_unordered(self.0.iter(), state);
    }
}

/// Namespace query whose text form addresses only authored symbolic contexts.
pub trait VariableNamespaceQuery {
    /// Borrow an exact owner or create an authored query without native parsing.
    fn variable_namespace_key(&self) -> Cow<'_, SourceNamespaceKey>;
}
impl VariableNamespaceQuery for SourceNamespaceKey {
    fn variable_namespace_key(&self) -> Cow<'_, SourceNamespaceKey> {
        Cow::Borrowed(self)
    }
}
impl VariableNamespaceQuery for str {
    fn variable_namespace_key(&self) -> Cow<'_, SourceNamespaceKey> {
        Cow::Owned(SourceNamespaceKey::authored(self))
    }
}
impl VariableNamespaceQuery for String {
    fn variable_namespace_key(&self) -> Cow<'_, SourceNamespaceKey> {
        self.as_str().variable_namespace_key()
    }
}
impl<T: VariableNamespaceQuery + ?Sized> VariableNamespaceQuery for &T {
    fn variable_namespace_key(&self) -> Cow<'_, SourceNamespaceKey> {
        (*self).variable_namespace_key()
    }
}

/// Reached namespace effects retaining original owners and component geometry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VariableNamespaceSet(FxHashSet<SourceNamespaceKey>);
impl Deref for VariableNamespaceSet {
    type Target = FxHashSet<SourceNamespaceKey>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl DerefMut for VariableNamespaceSet {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl VariableNamespaceSet {
    /// Test only the queried namespace domain.
    pub fn contains<Q: VariableNamespaceQuery + ?Sized>(&self, key: &Q) -> bool {
        self.0.contains(key.variable_namespace_key().as_ref())
    }
    /// Retain an exact owner or an explicitly authored symbolic key.
    pub fn insert(&mut self, key: impl Into<SourceNamespaceKey>) -> bool {
        self.0.insert(key.into())
    }
    /// Retire only the exact selected owner.
    pub fn remove<Q: VariableNamespaceQuery + ?Sized>(&mut self, key: &Q) -> bool {
        self.0.remove(key.variable_namespace_key().as_ref())
    }
}
impl<K: Into<SourceNamespaceKey>> Extend<K> for VariableNamespaceSet {
    fn extend<T: IntoIterator<Item = K>>(&mut self, iter: T) {
        self.0.extend(iter.into_iter().map(Into::into));
    }
}
impl<K: Into<SourceNamespaceKey>> FromIterator<K> for VariableNamespaceSet {
    fn from_iter<T: IntoIterator<Item = K>>(iter: T) -> Self {
        Self(iter.into_iter().map(Into::into).collect())
    }
}
impl<K: Into<SourceNamespaceKey>, const N: usize> From<[K; N]> for VariableNamespaceSet {
    fn from(items: [K; N]) -> Self {
        items.into_iter().collect()
    }
}
impl Hash for VariableNamespaceSet {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        hash_unordered(self.0.iter(), state);
    }
}
impl<'a> IntoIterator for &'a VariableNamespaceSet {
    type Item = &'a SourceNamespaceKey;
    type IntoIter = std::collections::hash_set::Iter<'a, SourceNamespaceKey>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Actual variable activation selected by executable source interpretation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum VariableExecutionFrame {
    /// Interpreter global frame, including uplevel #0.
    Global,
    /// Namespace-eval activation; Jim keeps its ordinary variables local.
    Namespace(String),
    /// Namespace-eval activation with a distinct executable source site.
    NamespaceActivation {
        /// Selected namespace table.
        namespace: String,
        /// Stable allocation site, distinct from its caller and sibling sites.
        identity: String,
    },
    /// Procedure or event activation with a defining namespace and identity.
    Procedure {
        /// Defining command namespace.
        namespace: String,
        /// Source execution identity of the activation.
        identity: String,
    },
    /// Receiver method activation whose local table is known independently of
    /// the receiver's namespace and instance storage.
    ReceiverMethod {
        /// Stable execution identity of this local activation.
        identity: String,
    },
    /// A foreign stack activation, whose namespace may be unavailable.
    Selected {
        /// Validated caller/absolute frame selector.
        selector: tcl_registry::FrameLevel,
        /// Proven selected frame namespace, when available.
        namespace: Option<String>,
    },
    /// Exact namespace identity retained independently of an activation layout.
    NamespaceIdentity {
        /// Original namespace incarnation and component boundaries.
        namespace: SourceNamespaceKey,
        /// Selected activation layout; display fields carry no lookup authority.
        frame: Box<VariableExecutionFrame>,
    },
    /// Neither the selected frame nor its namespace is known.
    #[default]
    Unknown,
}

impl VariableExecutionFrame {
    /// Attach an original namespace identity without changing frame selection.
    #[must_use]
    pub fn with_namespace_identity(self, namespace: SourceNamespaceKey) -> Self {
        if matches!(namespace, SourceNamespaceKey::Authored(_)) {
            self.into_layout()
        } else {
            Self::NamespaceIdentity {
                namespace,
                frame: Box::new(self.into_layout()),
            }
        }
    }

    fn into_layout(self) -> Self {
        match self {
            Self::NamespaceIdentity { frame, .. } => frame.into_layout(),
            frame => frame,
        }
    }

    /// Activation layout, excluding its independent namespace identity carrier.
    #[must_use]
    pub fn layout(&self) -> &Self {
        match self {
            Self::NamespaceIdentity { frame, .. } => frame.layout(),
            frame => frame,
        }
    }

    /// Original namespace identity; authored display-only frames return none.
    #[must_use]
    pub fn namespace_identity(&self) -> Option<&SourceNamespaceKey> {
        match self {
            Self::NamespaceIdentity { namespace, .. } => Some(namespace),
            _ => None,
        }
    }
}

/// Immutable allocation of one callable implementation's persistent storage.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CallableStorageIdentity {
    /// Source allocation instruction, independent of the callable's current name.
    pub site: CommandAllocationSite,
    /// Repeated allocation has no unique retained runtime implementation.
    pub incarnation: AllocationIncarnation,
    /// Implementation generation at this allocation.
    pub implementation_generation: u32,
}

/// Identity of a retained variable wrapper, rather than its current link target.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RawBindingSlotId {
    /// Wrapper allocated in a proved variable table and lifetime.
    Variable(Box<CellIdentity>),
    /// Private persistent variable allocated by one callable implementation.
    Callable {
        /// Immutable callable allocation.
        allocation: CallableStorageIdentity,
        /// Counted static-table name, independent of its source presentation.
        name: NameBytes,
    },
}

impl RawBindingSlotId {
    /// Exact retained wrapper allocation, distinct from its named source slot.
    #[must_use]
    pub fn storage_key(&self) -> VariableCellKey {
        VariableCellKey::RetainedSlot(Box::new(self.clone()))
    }
}

/// One reached object allocation in its actual caller activation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceObjectAllocation {
    /// Exact source instruction that invoked the manufacturer.
    pub site: CommandAllocationSite,
    /// Frame in which that invocation was evaluated.
    pub frame: VariableExecutionFrame,
    /// Bounded execution incarnation; repeated families supply no unique proof.
    pub incarnation: AllocationIncarnation,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_namespace_compatibility_names_use_tcl_spelling() {
        let cell = |namespace: &str| VariableCellKey::Namespace {
            identity: SourceNamespaceKey::authored(namespace),
            simple: "x".into(),
        };
        assert_eq!(cell("::").compatibility_name(), "x");
        assert_eq!(cell("::ns").compatibility_name(), "::ns::x");
        assert_ne!(cell("::"), VariableCellKey::Authored("x".into()));
    }

    #[test]
    fn namespace_advice_preserves_owner_geometry_and_authored_separation() {
        let namespace = SourceNamespaceKey::Native(
            tcl_runtime_api::native_compilation::NativeNamespaceContext {
                interpreter: tcl_runtime_api::native_compilation::NativeInterpreterIdentity {
                    owner: 17,
                    interpreter: 23,
                },
                token: 29,
                path: tcl_core_types::ByteNamespacePath::default().with_child("a::b"),
            },
        );
        let cell = VariableCellKey::Namespace {
            identity: namespace.clone(),
            simple: "value".into(),
        }
        .with_lifetime(31)
        .with_index("member");
        assert_eq!(
            cell.namespace_membership_for_advice(),
            Some(VariableNamespaceMembership::Retained(&namespace))
        );
        let nested = SourceNamespaceKey::Native(
            tcl_runtime_api::native_compilation::NativeNamespaceContext {
                interpreter: tcl_runtime_api::native_compilation::NativeInterpreterIdentity {
                    owner: 17,
                    interpreter: 23,
                },
                token: 30,
                path: tcl_core_types::ByteNamespacePath::from_segments(["a", "b"]),
            },
        );
        assert_eq!(namespace.display(), nested.display());
        let nested_cell = VariableCellKey::Namespace {
            identity: nested.clone(),
            simple: "value".into(),
        };
        assert_eq!(
            nested_cell.namespace_membership_for_advice(),
            Some(VariableNamespaceMembership::Retained(&nested))
        );
        assert_ne!(
            cell.namespace_membership_for_advice(),
            nested_cell.namespace_membership_for_advice()
        );
        let collision = VariableCellKey::Authored(cell.compatibility_name());
        assert!(!matches!(
            collision.namespace_membership_for_advice(),
            Some(VariableNamespaceMembership::Retained(_))
        ));
        let local = VariableCellKey::Activation {
            identity: "actual-call".into(),
            simple: "::named::value".into(),
        };
        assert_eq!(local.namespace_membership_for_advice(), None);
        let authored = VariableCellKey::Authored("named::value".into());
        assert_eq!(
            authored.namespace_membership_for_advice(),
            Some(VariableNamespaceMembership::Authored("named"))
        );
        assert!(!authored.is_namespace_storage());
    }

    #[test]
    fn activation_identity_uses_retained_structures_instead_of_display_labels() {
        // Implementation contract: naming.variable.invocation-caller-ssa-frame
        // docs/design/analysis/name-resolution-proofs/variable-invocation-caller-ssa-frame.md
        let cell = crate::place::CellIdentity {
            owner: crate::place::CellOwner::Activation("caller".to_owned()),
            name: "member".into(),
            generation: crate::place::CellGeneration::Incoming,
            interpreter: None,
            storage_domain: None,
            execution: None,
        };
        let wrapper =
            VariableCellKey::RetainedSlot(Box::new(RawBindingSlotId::Variable(Box::new(cell))))
                .with_lifetime(37)
                .with_index("key");
        assert_eq!(wrapper.activation_identity(), Some("caller"));
        let label = VariableCellKey::Authored(wrapper.compatibility_name());
        assert!(label.activation_identity().is_none());
        let namespace = VariableCellKey::Namespace {
            identity: SourceNamespaceKey::authored("::caller"),
            simple: "member".into(),
        };
        assert!(namespace.activation_identity().is_none());
    }

    #[test]
    fn authored_names_cannot_forge_lifetimes_or_array_elements() {
        let cell = VariableCellKey::Authored("::N::a".into());
        let lifetime = cell.clone().with_lifetime(42);
        let element = lifetime.clone().with_index("k");
        let forged_lifetime = VariableCellKey::Authored(lifetime.compatibility_name());
        let forged_element = VariableCellKey::Authored(element.compatibility_name());
        assert_ne!(lifetime, forged_lifetime);
        assert_ne!(element, forged_element);
        assert!(element.is_member_of(&lifetime));
        assert!(!element.is_member_of(&cell));
        assert!(!element.is_member_of(&cell.clone().with_lifetime(43)));
        assert!(!forged_element.is_member_of(&lifetime));
        assert!(element.is_in_namespace(&SourceNamespaceKey::authored("::N")));
        assert!(!forged_lifetime.is_in_namespace(&SourceNamespaceKey::authored("::N")));
        let mut facts = VariableCellTable::default();
        facts.insert(lifetime.clone(), "ACTUAL");
        facts.insert(forged_lifetime, "WRITTEN");
        assert_eq!(facts.get(&lifetime), Some(&"ACTUAL"));
        assert_eq!(facts.get(&lifetime.compatibility_name()), Some(&"WRITTEN"));
    }
}

/// A copy-on-write hash set for flow-state fields that are cloned per
/// program point and rarely written after the clone.
#[derive(Debug, Clone)]
pub struct SharedSet<T>(Arc<FxHashSet<T>>);
impl<T> Default for SharedSet<T> {
    fn default() -> Self {
        Self(Arc::new(FxHashSet::default()))
    }
}
impl<T: Eq + Hash> PartialEq for SharedSet<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}
impl<T: Eq + Hash> Eq for SharedSet<T> {}
impl<T> Deref for SharedSet<T> {
    type Target = FxHashSet<T>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<T: Clone> DerefMut for SharedSet<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}
impl<T: Clone + Eq + Hash> SharedSet<T> {
    /// Insert, sharing the set unchanged when `value` is already present.
    pub fn insert(&mut self, value: T) -> bool {
        !self.0.contains(&value) && Arc::make_mut(&mut self.0).insert(value)
    }
    /// Remove, sharing the set unchanged when `value` is absent.
    pub fn remove<Q>(&mut self, value: &Q) -> bool
    where
        T: std::borrow::Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        self.0.contains(value) && Arc::make_mut(&mut self.0).remove(value)
    }
    /// Retain, sharing the set unchanged when every value is kept.
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        if !self.0.iter().all(&mut keep) {
            Arc::make_mut(&mut self.0).retain(keep);
        }
    }
}
impl<T: Eq + Hash> FromIterator<T> for SharedSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self(Arc::new(iter.into_iter().collect()))
    }
}
impl<T: Clone + Eq + Hash> Extend<T> for SharedSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        // Values already present leave the set shared.
        let mut iter = iter
            .into_iter()
            .filter(|value| !self.0.contains(value))
            .peekable();
        if iter.peek().is_some() {
            let missing: Vec<T> = iter.collect();
            Arc::make_mut(&mut self.0).extend(missing);
        }
    }
}
impl<'a, T> IntoIterator for &'a SharedSet<T> {
    type Item = &'a T;
    type IntoIter = std::collections::hash_set::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
impl<T: Clone> IntoIterator for SharedSet<T> {
    type Item = T;
    type IntoIter = std::collections::hash_set::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        Arc::unwrap_or_clone(self.0).into_iter()
    }
}
impl<T: Eq + Hash, const N: usize> From<[T; N]> for SharedSet<T> {
    fn from(items: [T; N]) -> Self {
        items.into_iter().collect()
    }
}
