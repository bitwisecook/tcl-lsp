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

//! Full source-instance attestation beside represented contents-store offsets.
//!
//! Attestations follow exact typed cell slots. Native namespace incarnations,
//! retained allocations and array members never use reporting text as keys.

use crate::var_resolve::{ResolveContext, VariableProofRelocation, canonical_binding_value_key};
use std::sync::Arc;
use tcl_names::origin::{SourceOriginId, SourceOriginKind};
use tcl_names::place::{Place, PlaceKind};
use tcl_names::variable::{VariableCellKey, VariableCellTable};

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct ContentsSourceProofs {
    active: Option<Arc<SourceOriginId>>,
    sources: VariableCellTable<Arc<SourceOriginId>>,
}

impl ContentsSourceProofs {
    pub(crate) fn relocated(&self, relocation: &VariableProofRelocation) -> Self {
        Self {
            active: self
                .active
                .as_ref()
                .map(|source| relocation.source_origin(source)),
            sources: self
                .sources
                .iter()
                .map(|(key, source)| (relocation.cell_key(key), relocation.source_origin(source)))
                .collect(),
        }
    }

    pub(crate) fn restore(&mut self, child: &Self, selected: &impl Fn(&VariableCellKey) -> bool) {
        self.sources.retain(|key, _| !selected(key));
        self.sources.extend(
            child
                .sources
                .iter()
                .filter(|(key, _)| selected(key))
                .map(|(key, source)| (key.clone(), Arc::clone(source))),
        );
    }

    pub(crate) fn copy_slot(&mut self, original: &VariableCellKey, retained: &VariableCellKey) {
        if let Some(source) = self.sources.get(original).cloned() {
            self.sources.insert(retained.clone(), source);
        } else {
            self.sources.remove(retained);
        }
    }

    pub(crate) fn joined(&mut self, other: &Self) {
        self.sources
            .retain(|key, source| other.sources.get(key) == Some(source));
        if self.active != other.active {
            self.active = None;
        }
    }
}

impl ResolveContext {
    pub(crate) fn contents_source(&self, place: &Place) -> Option<&Arc<SourceOriginId>> {
        canonical_binding_value_key(place)
            .and_then(|key| self.contents_source_proofs.sources.get(&key))
    }

    pub(crate) fn contents_write_source(&self) -> Option<&Arc<SourceOriginId>> {
        self.contents_source_proofs.active.as_ref()
    }

    /// Select the source instance for subsequent reached stores. Changing this
    /// selection preserves the provenance of every untouched physical value.
    pub(crate) fn set_contents_write_source(&mut self, source: Option<Arc<SourceOriginId>>) {
        self.contents_source_proofs.active = source;
    }

    /// Whether every reaching represented store belongs to these exact authored
    /// bytes. This adds no value, lifetime, observer or execution proof.
    #[must_use]
    pub fn contents_have_authored_source(&self, place: &Place, source: &str) -> bool {
        canonical_binding_value_key(place).and_then(|key| self.contents_source_proofs.sources.get(&key))
            .is_some_and(|origin| matches!(origin.kind(), SourceOriginKind::Authored(text) if text.bytes() == source.as_bytes()))
    }

    /// Exact source identity of the surviving store, independent of presentation.
    #[must_use]
    pub fn contents_have_source(&self, place: &Place, source: &Arc<SourceOriginId>) -> bool {
        canonical_binding_value_key(place)
            .and_then(|key| self.contents_source_proofs.sources.get(&key))
            == Some(source)
    }

    pub(crate) fn record_contents_source(&mut self, place: &Place, conditional: bool) {
        let source = self.contents_source_proofs.active.clone();
        let broad = place.kind == PlaceKind::Unknown
            || place.kind == PlaceKind::ArrayWhole
            || place
                .index
                .as_ref()
                .is_some_and(|index| index.kind != tcl_names::place::IndexKind::Literal);
        self.contents_source_proofs.sources.retain(|key, retained| {
            let affected = self
                .contents_presence_slots
                .get(key)
                .is_none_or(|slot| tcl_names::place::overlap(place, slot));
            !affected
                || (!place.observed && source.as_ref() == Some(retained) && (conditional || broad))
        });
        if !broad
            && !conditional
            && !place.observed
            && let (Some(key), Some(source)) = (canonical_binding_value_key(place), source)
        {
            self.contents_source_proofs.sources.insert(key, source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_namespace_contents_sources_cannot_be_replaced_by_rendered_names() {
        use tcl_core_types::ByteNamespacePath;
        use tcl_names::namespace::SourceNamespaceKey;
        use tcl_names::place::{CellGeneration, CellIdentity, CellOwner};
        use tcl_runtime_api::native_compilation::{
            NativeInterpreterIdentity, NativeNamespaceContext,
        };

        let mut context = ResolveContext::for_function("::p");
        let source = Arc::new(SourceOriginId::authored(&"original native store".into()));
        let namespace = SourceNamespaceKey::Native(NativeNamespaceContext {
            interpreter: NativeInterpreterIdentity {
                owner: 11,
                interpreter: 0,
            },
            token: 1,
            path: ByteNamespacePath::from_segments([b"A".as_slice(), b":q".as_slice()]),
        });
        let mut native = tcl_names::place::scalar("x", namespace.display().unwrap(), false);
        native.cell = Some(CellIdentity {
            owner: CellOwner::NamespaceIdentity(Box::new(namespace)),
            name: "x".into(),
            generation: CellGeneration::Incoming,
            interpreter: None,
            storage_domain: None,
            execution: None,
        });
        let key = canonical_binding_value_key(&native).unwrap();
        let forged =
            tcl_names::place::scalar(key.compatibility_name(), tcl_names::place::LOCAL_NS, false);
        context.set_contents_write_source(Some(Arc::clone(&source)));
        context.record_contents_write(&native, 0, false);
        assert!(context.contents_have_source(&native, &source));
        assert_eq!(context.contents_source(&forged), None);

        let foreign = Arc::new(SourceOriginId::authored(&"unrelated authored store".into()));
        context.set_contents_write_source(Some(Arc::clone(&foreign)));
        context.record_contents_write(&forged, 1, false);
        assert!(context.contents_have_source(&native, &source));
        assert!(context.contents_have_source(&forged, &foreign));
    }
}
