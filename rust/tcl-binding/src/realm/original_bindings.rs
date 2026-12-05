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

//! Complete original point projections under one immutable source realm.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::CommandBindingRealm;
use crate::command_binding::SourceInvocationBinding;

const MAX_RETAINED_BINDINGS: usize = 65_536;

/// Immutable realm clones share derived point results. A replacement realm,
/// including one built from changed source, config, Registry or entry, starts
/// fresh. The complete original inventories remain owned by that realm.
#[derive(Debug, Clone, Default)]
pub(super) struct OriginalInvocationBindingCache {
    entries: Arc<Mutex<HashMap<u32, Arc<SourceInvocationBinding>>>>,
}

impl OriginalInvocationBindingCache {
    pub(super) fn clear(&self) {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    fn get_or_prepare(
        &self,
        offset: u32,
        prepare: impl FnOnce() -> SourceInvocationBinding,
    ) -> Arc<SourceInvocationBinding> {
        // Implementation contract: naming.source.original-invocation-projection-memo
        // docs/design/analysis/name-resolution-proofs/original-invocation-projection-memo.md
        if let Some(retained) = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&offset)
            .cloned()
        {
            return retained;
        }
        let prepared = Arc::new(prepare());
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(retained) = entries.get(&offset) {
            return Arc::clone(retained);
        }
        if entries.len() < MAX_RETAINED_BINDINGS {
            entries.insert(offset, Arc::clone(&prepared));
        }
        prepared
    }
}

impl CommandBindingRealm {
    /// The shared original query ignores its presentation head and selects
    /// every genuine point at this offset under the sealed realm's retained
    /// root/config/Registry/entry/lookup/variable inventories. Only that complete
    /// derived result is shared; compiler and current-purpose guards remain on
    /// the same receipt. A cache hit cannot select another interpretation.
    pub(super) fn retained_original_invocation(&self, offset: u32) -> Arc<SourceInvocationBinding> {
        // Implementation contract: naming.source.original-invocation-projection-memo
        // docs/design/analysis/name-resolution-proofs/original-invocation-projection-memo.md
        self.original_bindings.get_or_prepare(offset, || {
            #[cfg(debug_assertions)]
            let started = tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_SOURCE_PHASES")
                .is_some()
                .then(std::time::Instant::now);
            let binding = self.bindings.invocation_at_source("", offset);
            #[cfg(debug_assertions)]
            if let Some(started) = started {
                eprintln!(
                    "SOURCE_INVOCATION_PROJECT site={offset} ms={} targets={} unknown={}",
                    started.elapsed().as_millis(),
                    binding.targets.len(),
                    binding.unknown
                );
            }
            binding
        })
    }

    /// Reuse this immutable realm's exact invocation for a readonly original
    /// operand. A caller-supplied span cannot select another point, image,
    /// configuration or frozen value context.
    pub fn original_written_name_input_at_invocation_span(
        &self,
        image: &tcl_lexer::SourceImage,
        config: tcl_lexer::LexerConfig,
        offset: u32,
        span: tcl_lexer::Span,
    ) -> Option<crate::signature_scan::scope::SignatureSourceNameInput> {
        // Implementation contract: naming.source.original-point-operand-projection
        // docs/design/analysis/name-resolution-proofs/original-point-operand-projection.md
        self.matches_original_source_image(image, config)
            .then_some(())?;
        self.retained_original_invocation(offset)
            .original_written_name_input_at_invocation_span(image, config, span)
    }
}
