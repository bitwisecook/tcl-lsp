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

//! Jim's original subcommand cache, independent of Enum and C Index primaries.

use crate::NativeIndexCache;
use alloc::sync::Arc;
use core::any::TypeId;

/// Retained original subcommand table and selected entry. This is storage;
/// the selected native parser separately authenticates the issuing table.
#[derive(Clone, Debug)]
pub struct NativeJimSubcommandCache {
    entry: NativeIndexCache,
    owner: TableOwner,
}

#[derive(Clone, Debug)]
enum TableOwner {
    Shared(Arc<()>),
    Static(&'static TypeId),
}

impl NativeJimSubcommandCache {
    /// Retain an independently owned original subcommand declaration receipt.
    #[must_use]
    pub fn new(entry: NativeIndexCache, owner: Arc<()>) -> Self {
        Self {
            entry,
            owner: TableOwner::Shared(owner),
        }
    }

    /// Retain the identity of an immutable table whose issuer owns a private,
    /// declaration-specific marker type.
    #[must_use]
    pub fn for_static_table<Owner: 'static>(entry: NativeIndexCache) -> Self {
        Self {
            entry,
            owner: TableOwner::Static(const { &TypeId::of::<Owner>() }),
        }
    }

    /// Compare the independently held actual table birth, never reconstructing it.
    #[must_use]
    pub fn table_owner_is(&self, owner: &Arc<()>) -> bool {
        matches!(&self.owner, TableOwner::Shared(retained) if Arc::ptr_eq(retained, owner))
    }

    /// Check the immutable declaration's nominal owner, independently of the
    /// retained table's equality key.
    #[must_use]
    pub fn static_table_owner_is<Owner: 'static>(&self) -> bool {
        matches!(self.owner, TableOwner::Static(retained) if *retained == TypeId::of::<Owner>())
    }

    /// Equality key for the retained table, never pointer access authority.
    #[must_use]
    pub fn table_identity(&self) -> usize {
        self.entry.table_identity()
    }

    /// Selected entry in that original table.
    #[must_use]
    pub const fn index(&self) -> usize {
        self.entry.index()
    }
}
