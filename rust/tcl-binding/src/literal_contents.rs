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

//! Bounded physical contents alternatives for operand-layout consensus.

use crate::var_resolve::{ContentsPresence, ResolveContext, VariableProofRelocation};
use tcl_model::bounded_set::BoundedSet;
use tcl_names::place::{CellGeneration, Place};
use tcl_registry::facts::FactView;

const MAX_ALTERNATIVES: usize = 8;
const MAX_TEXT_BYTES: usize = 8192;

/// A closed set of texts from the same selected physical receiver.
/// This purpose proof does not supply a constant or an execution target.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClosedLiteralContents {
    receiver: Place,
    values: BoundedSet<String, MAX_ALTERNATIVES>,
}

impl ClosedLiteralContents {
    /// Exact string alternatives, sorted without numeric or list equivalence.
    #[must_use]
    pub fn values(&self) -> &[String] {
        self.values.as_slice()
    }

    /// The physical receiver whose contents supply these alternatives.
    #[must_use]
    pub const fn receiver(&self) -> &Place {
        &self.receiver
    }

    fn from_values(receiver: Place, values: impl IntoIterator<Item = String>) -> Option<Self> {
        let mut values = BoundedSet::from_iter_bounded(values)?;
        if values.is_empty()
            || values
                .iter()
                .try_fold(0usize, |bytes, value| {
                    bytes
                        .checked_add(value.len())
                        .filter(|bytes| *bytes <= MAX_TEXT_BYTES)
                })
                .is_none()
        {
            return None;
        }
        values.canonicalise();
        Some(Self { receiver, values })
    }

    fn same_receiver(&self, receiver: &Place) -> bool {
        self.receiver.cell == receiver.cell
            && self.receiver.index == receiver.index
            && self.receiver.keys == receiver.keys
            && self.receiver.kind == receiver.kind
    }

    pub(crate) fn relocated(&self, relocation: &VariableProofRelocation) -> Self {
        Self {
            receiver: relocation.place(&self.receiver),
            values: self.values.clone(),
        }
    }

    pub(crate) fn at_receiver(&self, receiver: &Place) -> Self {
        Self {
            receiver: receiver.clone(),
            values: self.values.clone(),
        }
    }
}

/// Purpose-only contents alternatives with an explicit unenumerated residual.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LiteralContentsAlternatives {
    /// Every possible value is retained for the same current physical cell.
    Closed(Box<ClosedLiteralContents>),
    /// Contents, observer effects, receiver identity, or the bound are unproved.
    Unknown,
}

impl LiteralContentsAlternatives {
    fn closed(contents: ClosedLiteralContents) -> Self {
        Self::Closed(Box::new(contents))
    }
}

impl ResolveContext {
    /// Query bounded text alternatives at a selected read boundary. Missing or
    /// mixed presence, retired lifetimes and read observers remain unknown.
    /// Singleton literal and SSA constant queries retain their own contracts.
    #[must_use]
    pub fn literal_contents_alternatives_at(
        &self,
        receiver: &Place,
        registry: FactView<'_>,
    ) -> LiteralContentsAlternatives {
        let Some(cell) = &receiver.cell else {
            return LiteralContentsAlternatives::Unknown;
        };
        if receiver.dynamic
            || receiver.observed
            || crate::var_resolve::project_access(
                receiver.clone(),
                self,
                tcl_registry::TraceOperation::Read,
            )
            .observed
            || self.contents_presence(receiver) != ContentsPresence::Defined
            || self.store_would_error(receiver)
            || cell.generation == CellGeneration::Unknown
            || cell.generation
                != self
                    .generations
                    .get(&crate::var_resolve::cell_key(receiver))
                    .copied()
                    .unwrap_or_default()
            || self.implicit_read_changes_value(receiver, registry)
        {
            return LiteralContentsAlternatives::Unknown;
        }
        let Some(key) = crate::var_resolve::canonical_binding_value_key(receiver) else {
            return LiteralContentsAlternatives::Unknown;
        };
        if let Some(value) = self.literal_contents_at(receiver, registry) {
            return ClosedLiteralContents::from_values(receiver.clone(), [value.to_owned()])
                .map_or(
                    LiteralContentsAlternatives::Unknown,
                    LiteralContentsAlternatives::closed,
                );
        }
        self.closed_literal_contents
            .get(&key)
            .filter(|contents| contents.same_receiver(receiver))
            .cloned()
            .map_or(
                LiteralContentsAlternatives::Unknown,
                LiteralContentsAlternatives::closed,
            )
    }

    /// Resolve only the original substitution spelling before querying the same
    /// physical contents purpose. This does not turn alternatives into a word.
    #[must_use]
    pub fn substitution_literal_alternatives(
        &self,
        spelling: &str,
        registry: FactView<'_>,
    ) -> LiteralContentsAlternatives {
        let receiver = crate::var_resolve::resolve_substitution_access(
            spelling,
            self,
            registry,
            tcl_registry::TraceOperation::Read,
        );
        self.literal_contents_alternatives_at(&receiver, registry)
    }

    pub(crate) fn retain_literal_values(
        &mut self,
        keep: impl Fn(&tcl_names::variable::VariableCellKey) -> bool,
    ) {
        self.constant_values.retain(|key, _| keep(key));
        self.closed_literal_contents.retain(|key, _| keep(key));
        self.original_name_values.retain(|key, _| keep(key));
    }

    pub(crate) fn forget_literal_value<Q: tcl_names::variable::VariableCellKeyQuery + ?Sized>(
        &mut self,
        key: &Q,
    ) {
        self.constant_values.remove(key);
        self.closed_literal_contents.remove(key);
        self.original_name_values.remove(key);
    }

    pub(crate) fn store_literal_value(
        &mut self,
        key: impl Into<tcl_names::variable::VariableCellKey>,
        value: String,
    ) {
        let key = key.into();
        self.closed_literal_contents.remove(&key);
        self.original_name_values.remove(&key);
        self.constant_values.insert(key, value);
    }

    pub(crate) fn join_literal_contents(&mut self, other: &Self) {
        // Each key once: from the first table that holds it.
        let keys = self
            .constant_values
            .unshared_entries(&other.constant_values)
            .map(|(key, _)| key)
            .chain(
                other
                    .constant_values
                    .unshared_entries(&self.constant_values)
                    .map(|(key, _)| key)
                    .filter(|key| !self.constant_values.contains_key(*key)),
            )
            .chain(self.closed_literal_contents.keys().filter(|key| {
                !self.constant_values.contains_key(*key)
                    && !other.constant_values.contains_key(*key)
            }))
            .chain(other.closed_literal_contents.keys().filter(|key| {
                !self.constant_values.contains_key(*key)
                    && !other.constant_values.contains_key(*key)
                    && !self.closed_literal_contents.contains_key(*key)
            }));
        let mut joined = tcl_names::variable::VariableCellTable::default();
        for key in keys {
            if self
                .constant_values
                .get(key)
                .is_some_and(|value| other.constant_values.get(key) == Some(value))
            {
                continue;
            }
            let Some(left) = self.literal_contents_for_join(key) else {
                continue;
            };
            let Some(right) = other.literal_contents_for_join(key) else {
                continue;
            };
            if !left.same_receiver(&right.receiver) {
                continue;
            }
            if let Some(contents) = ClosedLiteralContents::from_values(
                left.receiver.clone(),
                left.values.into_iter().chain(right.values),
            ) {
                joined.insert(key.clone(), contents);
            }
        }
        if joined != self.closed_literal_contents {
            self.closed_literal_contents = joined;
        }
    }

    fn literal_contents_for_join(
        &self,
        key: &tcl_names::variable::VariableCellKey,
    ) -> Option<ClosedLiteralContents> {
        let receiver = self
            .contents_presence_slots
            .get(key)
            .map(std::sync::Arc::as_ref)
            .or_else(|| {
                self.closed_literal_contents
                    .get(key)
                    .map(ClosedLiteralContents::receiver)
            })?;
        let cell = receiver.cell.as_ref()?;
        if receiver.dynamic
            || receiver.observed
            || self.contents_presence(receiver) != ContentsPresence::Defined
            || cell.generation == CellGeneration::Unknown
            || cell.generation
                != self
                    .generations
                    .get(&crate::var_resolve::cell_key(receiver))
                    .copied()
                    .unwrap_or_default()
        {
            return None;
        }
        if let Some(value) = self.constant_values.get(key) {
            return ClosedLiteralContents::from_values(receiver.clone(), [value.clone()]);
        }
        self.closed_literal_contents
            .get(key)
            .filter(|contents| contents.same_receiver(receiver))
            .cloned()
    }
}
