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

//! Bounded source-context and transform receipts for an editor connection.

use std::collections::VecDeque;
use std::sync::Arc;

use tcl_ide_model::wire_session::EditorWireSession;

const RECEIPTS_PER_PURPOSE: usize = 128;

/// A receipt ledger with a single issuer and issuance sequence per connection.
/// Each purpose has its own store, so a context receipt cannot recover an edit.
pub struct TransformLedger<Context, Result> {
    issuer: Option<EditorWireSession>,
    next: u64,
    results: VecDeque<(String, Arc<Result>)>,
    contexts: VecDeque<(String, Arc<Context>)>,
}

impl<Context, Result> Default for TransformLedger<Context, Result> {
    fn default() -> Self {
        Self {
            issuer: EditorWireSession::allocate(),
            next: 0,
            results: VecDeque::new(),
            contexts: VecDeque::new(),
        }
    }
}

impl<Context, Result> TransformLedger<Context, Result> {
    /// Store a transform result after the host has checked publication currency.
    #[must_use]
    pub fn insert_result(&mut self, result: Result) -> Option<(String, EditorWireSession)> {
        let (id, issuer) = self.issue()?;
        retain_receipt(&mut self.results, id.clone(), Arc::new(result));
        Some((id, issuer))
    }

    /// Store a source context after the host has checked publication currency.
    #[must_use]
    pub fn insert_context(&mut self, context: Arc<Context>) -> Option<(String, EditorWireSession)> {
        let (id, issuer) = self.issue()?;
        retain_receipt(&mut self.contexts, id.clone(), context);
        Some((id, issuer))
    }

    /// Recover a context from this connection's context store.
    #[must_use]
    pub fn context(&self, id: &str, issuer: EditorWireSession) -> Option<Arc<Context>> {
        self.recover(&self.contexts, id, issuer)
    }

    /// Recover an edit from this connection's transform store.
    #[must_use]
    pub fn result(&self, id: &str, issuer: EditorWireSession) -> Option<Arc<Result>> {
        self.recover(&self.results, id, issuer)
    }

    fn issue(&mut self) -> Option<(String, EditorWireSession)> {
        let issuer = self.issuer?;
        self.next = self.next.checked_add(1)?;
        Some((self.next.to_string(), issuer))
    }

    fn recover<T>(
        &self,
        entries: &VecDeque<(String, Arc<T>)>,
        id: &str,
        issuer: EditorWireSession,
    ) -> Option<Arc<T>> {
        if self.issuer != Some(issuer) {
            return None;
        }
        entries
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, entry)| Arc::clone(entry))
    }
}

fn retain_receipt<T>(entries: &mut VecDeque<(String, Arc<T>)>, id: String, entry: Arc<T>) {
    debug_assert!(entries.len() <= RECEIPTS_PER_PURPOSE);
    if entries.len() == RECEIPTS_PER_PURPOSE {
        entries.pop_front();
    }
    entries.push_back((id, entry));
}
