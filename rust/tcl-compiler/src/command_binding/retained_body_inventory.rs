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

//! Namespace projections of one completed, immutable source inventory.
//!
//! Each owner retains the complete source interpretation, including original
//! input, store, configuration, origin and namespace receipts. Only the existing
//! structural namespace selection is memoized. Body ranges, expression stages,
//! current metadata and native admission remain independent queries. A selected
//! child owns a separate memo over its filtered inventory; it cannot recover
//! observations discarded by its parent selection.
//! Sharing retains those observations, not their present execution validity:
//! existing point, module and native-generation guards still decide each query.

use super::SourceCommandBindings;
use std::collections::HashMap;
use std::ops::Deref;
use std::sync::{Arc, Mutex, OnceLock};
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::origin::{ExecutedScriptSource, SourceOriginId};

// Complete semantic identity selects an entry; hashes only select buckets.
type ProjectionKey = (Arc<SourceOriginId>, SourceNamespaceKey);
type ProjectionEntry = Arc<OnceLock<Option<RetainedSourceBodyInventory>>>;

#[cfg_attr(not(any(test, debug_assertions)), derive(Default))]
struct BodyProjectionMemo {
    entries: Mutex<HashMap<ProjectionKey, ProjectionEntry>>,
    #[cfg(any(test, debug_assertions))]
    trace: bool,
    #[cfg(any(test, debug_assertions))]
    requests: std::sync::atomic::AtomicUsize,
    #[cfg(any(test, debug_assertions))]
    captures: std::sync::atomic::AtomicUsize,
}

#[cfg(any(test, debug_assertions))]
impl Default for BodyProjectionMemo {
    fn default() -> Self {
        Self {
            entries: Mutex::default(),
            trace: tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_SOURCE_PHASES").is_some(),
            requests: std::sync::atomic::AtomicUsize::default(),
            captures: std::sync::atomic::AtomicUsize::default(),
        }
    }
}

/// Exact-offset original invocation projections of one completed inventory
/// (`naming.source.original-invocation-projection-memo`). Lowering stamps every
/// command's descendant points again for each enclosing token vector, so a
/// nested body would otherwise re-derive each inner point once per enclosing
/// level. The complete derived result is shared, never another interpretation.
#[derive(Default)]
struct InvocationProjectionMemo {
    entries: Mutex<HashMap<u32, Arc<super::SourceInvocationBinding>>>,
}

/// Bound on retained point projections per completed body inventory.
const MAX_RETAINED_INVOCATIONS: usize = 65_536;

impl InvocationProjectionMemo {
    fn get_or_prepare(
        &self,
        offset: u32,
        prepare: impl FnOnce() -> super::SourceInvocationBinding,
    ) -> Arc<super::SourceInvocationBinding> {
        // Implementation contract: naming.source.original-invocation-projection-memo
        // docs/design/analysis/name-resolution-proofs/original-invocation-projection-memo.md
        if let Some(retained) = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&offset)
        {
            return Arc::clone(retained);
        }
        let prepared = Arc::new(prepare());
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(retained) = entries.get(&offset) {
            return Arc::clone(retained);
        }
        if entries.len() < MAX_RETAINED_INVOCATIONS {
            entries.insert(offset, Arc::clone(&prepared));
        }
        prepared
    }
}

/// A completed inventory used read-only by lowering. There is no mutable
/// projection or borrowed builder escape: every changed source interpretation
/// must construct a new owner, even when its text or namespace label is equal.
#[derive(Clone)]
#[doc(hidden)]
pub struct RetainedSourceBodyInventory {
    bindings: Arc<SourceCommandBindings>,
    projections: Arc<BodyProjectionMemo>,
    logical_realm: Arc<OnceLock<Option<crate::realm::CommandBindingRealm>>>,
    invocations: Arc<InvocationProjectionMemo>,
}

impl std::fmt::Debug for RetainedSourceBodyInventory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RetainedSourceBodyInventory")
            .field("bindings", &self.bindings)
            .finish_non_exhaustive()
    }
}

impl From<SourceCommandBindings> for RetainedSourceBodyInventory {
    fn from(bindings: SourceCommandBindings) -> Self {
        Self {
            bindings: Arc::new(bindings),
            projections: Arc::default(),
            logical_realm: Arc::default(),
            invocations: Arc::default(),
        }
    }
}

impl Deref for RetainedSourceBodyInventory {
    type Target = SourceCommandBindings;

    fn deref(&self) -> &Self::Target {
        &self.bindings
    }
}

impl RetainedSourceBodyInventory {
    /// Reuse the inventory's complete Logical owner for conditional word advice.
    /// Other purposes retain their original point-only stamping and refusals.
    pub(crate) fn stamp_original_tokens(
        &self,
        tokens: &mut crate::command_binding::ir::CommandTokens,
    ) {
        match self.logical_realm.get_or_init(|| {
            crate::realm::original_logical_realm_from_source_bindings(&self.bindings)
        }) {
            Some(realm) => realm.stamp_original_tokens(tokens),
            None => self
                .bindings
                .stamp_original_tokens_with_bindings(tokens, |offset| {
                    self.invocations
                        .get_or_prepare(offset, || self.bindings.invocation_at_source("", offset))
                        .as_ref()
                        .clone()
                }),
        }
    }

    /// Share only the exact structural projection of this immutable owner.
    /// The existing selector is namespace-wide: the script's range and mapping
    /// deliberately stay with later per-body queries. No reached operation,
    /// source parsing, registry reconstruction or callback runs under the mutex.
    pub(crate) fn selected_source_in_context(
        &self,
        script: &ExecutedScriptSource,
        namespace: &SourceNamespaceKey,
    ) -> Option<Self> {
        #[cfg(any(test, debug_assertions))]
        if cfg!(test) || self.projections.trace {
            self.projections
                .requests
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let entry = {
            let mut entries = self
                .projections
                .entries
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Arc::clone(
                entries
                    .entry((Arc::clone(&script.origin), namespace.clone()))
                    .or_default(),
            )
        };
        let selected = entry
            .get_or_init(|| {
                #[cfg(any(test, debug_assertions))]
                if cfg!(test) || self.projections.trace {
                    self.projections
                        .captures
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                self.bindings
                    .selected_source_in_context(script, namespace)
                    .map(Self::from)
            })
            .clone();
        #[cfg(any(test, debug_assertions))]
        if self.projections.trace {
            eprintln!(
                "SOURCE_BODY_PROJECTION requests={} captures={} points={} reads={}",
                self.projections
                    .requests
                    .load(std::sync::atomic::Ordering::Relaxed),
                self.projections
                    .captures
                    .load(std::sync::atomic::Ordering::Relaxed),
                selected
                    .as_ref()
                    .map_or(0, |selected| selected.points.len()),
                selected
                    .as_ref()
                    .map_or(0, |selected| selected.variable_accesses.len()),
            );
        }
        selected
    }
}
