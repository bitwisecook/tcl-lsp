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

//! Static layout projections of one immutable lookup point.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::SourceInvocationBinding;
use tcl_names::namespace::SourceNamespaceKey;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct LayoutProjectionKey {
    pub(super) namespace: SourceNamespaceKey,
    pub(super) head: tcl_lexer::NativeWord,
    pub(super) config: tcl_lexer::LexerConfig,
    pub(super) dialect: tcl_native_model::InvocationDialect,
    pub(super) logical_source: bool,
}

/// A projection reads only its point's retained state and the key, so one
/// answer serves every declaration row that shares the point. A detached
/// clone or a joined point starts empty; the memo is not semantic state.
#[derive(Debug, Default)]
pub(super) struct LayoutProjectionMemo {
    projections: Mutex<HashMap<LayoutProjectionKey, Option<Arc<SourceInvocationBinding>>>>,
}

impl Clone for LayoutProjectionMemo {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl LayoutProjectionMemo {
    pub(super) fn get_or_project(
        &self,
        key: LayoutProjectionKey,
        project: impl FnOnce(&LayoutProjectionKey) -> Option<SourceInvocationBinding>,
    ) -> Option<Arc<SourceInvocationBinding>> {
        if let Some(known) = self.projections.lock().unwrap().get(&key) {
            return known.clone();
        }
        let projected = project(&key).map(Arc::new);
        self.projections
            .lock()
            .unwrap()
            .entry(key)
            .or_insert(projected)
            .clone()
    }
}
