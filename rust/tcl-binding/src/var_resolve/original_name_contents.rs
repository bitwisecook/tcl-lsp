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

//! Original produced bytes at exact live variable cells. Numeric cache state,
//! immutable historical values and current read correspondence are separate.

use super::{
    ContentsOrigin, ContentsPresence, ResolveContext, VariableProofRelocation,
    canonical_binding_value_key,
};
use crate::command_binding::original_name_value::OriginalProducedNameValue;
use tcl_names::place::{Place, PlaceKind};
use tcl_registry::TraceOperation;
use tcl_registry::facts::FactView;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct StoredOriginalNameValue {
    receiver: Place,
    origin: ContentsOrigin,
    value: OriginalProducedNameValue,
}

impl StoredOriginalNameValue {
    pub(super) fn relocated(&self, relocation: &VariableProofRelocation) -> Self {
        Self {
            receiver: relocation.place(&self.receiver),
            origin: relocation.contents_origin(&self.origin),
            value: self.value.clone(),
        }
    }

    pub(super) fn joined(&self, other: &Self) -> Option<Self> {
        if !same_receiver(&self.receiver, &other.receiver) {
            return None;
        }
        Some(Self {
            receiver: self.receiver.clone(),
            origin: self.origin.joined(&other.origin),
            value: self.value.joined(&other.value)?,
        })
    }
}

fn same_receiver(left: &Place, right: &Place) -> bool {
    left.cell == right.cell
        && left.index == right.index
        && left.keys == right.keys
        && left.kind == right.kind
}

/// A value-free normal source read. This does not supply contents, representation,
/// an original word, a native header or an incoming argument object root.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct OriginalNormalValueRead {
    receiver: Place,
    origin: ContentsOrigin,
    dialect: tcl_native_model::InvocationDialect,
}

impl OriginalNormalValueRead {
    pub(crate) fn is_current(&self, context: &ResolveContext, registry: FactView<'_>) -> bool {
        context.invocation_dialect == Some(self.dialect)
            && context.contents_origin(&self.receiver) == self.origin
            && context.read_produces_value(&self.receiver, registry)
    }
}

/// Current read-only byte correspondence at a quiet normal read. The retained
/// value remains independently historical; the receipt also rechecks the cell.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct OriginalNameValueRead {
    normal: OriginalNormalValueRead,
    stored: StoredOriginalNameValue,
    dictionary_root: Option<Box<OriginalNameValueRead>>,
}

impl OriginalNameValueRead {
    pub(crate) fn value(&self) -> &OriginalProducedNameValue {
        &self.stored.value
    }

    pub(crate) fn is_current(&self, context: &ResolveContext, registry: FactView<'_>) -> bool {
        self.normal.is_current(context, registry)
            && self.stored.value.is_current(context)
            && match &self.dictionary_root {
                Some(root) => root.is_current(context, registry),
                None => {
                    canonical_binding_value_key(&self.normal.receiver)
                        .and_then(|key| context.original_name_values.get(&key))
                        == Some(&self.stored)
                }
            }
    }
}

impl ResolveContext {
    pub(crate) fn original_normal_value_read(
        &self,
        receiver: &Place,
        registry: FactView<'_>,
    ) -> Option<OriginalNormalValueRead> {
        self.read_produces_value(receiver, registry)
            .then(|| OriginalNormalValueRead {
                receiver: receiver.clone(),
                origin: self.contents_origin(receiver),
                dialect: self
                    .invocation_dialect
                    .expect("read kernel selects its dialect"),
            })
    }

    /// Install a separately authenticated original value after a proved exact
    /// store. This checks the write receiver and current defined contents; it
    /// does not infer that execution succeeded from known bytes alone.
    pub(crate) fn retain_original_name_value(
        &mut self,
        receiver: &Place,
        value: &OriginalProducedNameValue,
        registry: FactView<'_>,
    ) -> bool {
        let Some(key) = canonical_binding_value_key(receiver) else {
            return false;
        };
        self.original_name_values.remove(&key);
        if receiver.observed
            || receiver.dynamic
            || !matches!(receiver.kind, PlaceKind::Scalar | PlaceKind::ArrayElem)
            || self.contents_presence(receiver) != ContentsPresence::Defined
            || !self.current_contents_generation(receiver)
            || self.store_would_error(receiver)
            || !value.is_current(self)
        {
            return false;
        }
        let observers = self.variable_observers_at(receiver, TraceOperation::Write, registry);
        if observers.unknown_residual
            || !observers.callbacks.is_empty()
            || !observers.possible_callbacks.is_empty()
        {
            return false;
        }
        self.original_name_values.insert(
            key,
            StoredOriginalNameValue {
                receiver: receiver.clone(),
                origin: self.contents_origin(receiver),
                value: value.clone(),
            },
        );
        true
    }

    pub(crate) fn original_name_read_result(
        &self,
        receiver: &Place,
        registry: FactView<'_>,
    ) -> Option<OriginalNameValueRead> {
        let normal = self.original_normal_value_read(receiver, registry)?;
        if receiver.kind == PlaceKind::ArrayElem
            && self.invocation_dialect?.variable_container_model
                == Some(tcl_dialect::VariableContainerModel::DictionaryValue)
        {
            let mut root = receiver.base();
            root.kind = PlaceKind::Scalar;
            if let Some(root_read) = self.original_name_read_result(&root, registry) {
                let index = receiver.index.as_ref()?;
                let ordinal = self.invocation_dialect?.dictionary_variable_value_ordinal(
                    root_read.value().bytes(),
                    index.value.as_bytes(),
                )?;
                let input = crate::signature_scan::name_value::SignatureSourceNameValue::from_dictionary_variable_element(
                    &root_read, receiver, ordinal,
                )?;
                let value = OriginalProducedNameValue::from_source_input(
                    &crate::signature_scan::scope::SignatureSourceNameInput::OriginalValue(input),
                    self,
                )?;
                return Some(OriginalNameValueRead {
                    stored: StoredOriginalNameValue {
                        receiver: receiver.clone(),
                        origin: normal.origin.clone(),
                        value,
                    },
                    normal,
                    dictionary_root: Some(Box::new(root_read)),
                });
            }
        }
        let stored = self
            .original_name_values
            .get(&canonical_binding_value_key(receiver)?)?;
        if !same_receiver(receiver, &stored.receiver)
            || stored.origin != normal.origin
            || !stored.value.is_current(self)
        {
            return None;
        }
        Some(OriginalNameValueRead {
            normal,
            stored: stored.clone(),
            dictionary_root: None,
        })
    }

    pub(super) fn join_original_name_values(&mut self, other: &Self) {
        let mut changes = Vec::new();
        for (key, left) in self
            .original_name_values
            .unshared_entries(&other.original_name_values)
        {
            let joined = match other.original_name_values.get(key) {
                Some(right) if right == left => continue,
                Some(right) => left.joined(right),
                None => None,
            };
            changes.push((key.clone(), joined));
        }
        for (key, joined) in changes {
            match joined {
                Some(joined) => self.original_name_values.insert(key, joined),
                None => self.original_name_values.remove(&key),
            };
        }
    }
}
