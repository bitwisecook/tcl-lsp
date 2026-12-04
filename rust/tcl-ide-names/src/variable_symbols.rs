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

//! Typed variable-symbol maps for IDE consumers.

use tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableSymbol;

/// A storage map for immutable typed variable-symbol equality. Source caches
/// stay in values; their hash is only a bucket selector and never an identity.
pub struct VariableSymbolMap<V> {
    buckets: std::collections::HashMap<u64, Vec<(SignatureSourceVariableSymbol, V)>>,
}

impl<V> Default for VariableSymbolMap<V> {
    fn default() -> Self {
        Self {
            buckets: std::collections::HashMap::new(),
        }
    }
}

impl<V> VariableSymbolMap<V> {
    fn bucket(&self, symbol: &SignatureSourceVariableSymbol) -> u64 {
        use std::hash::BuildHasher;
        self.buckets.hasher().hash_one(symbol)
    }

    /// Borrow only after comparing the complete typed symbol inside its bucket.
    #[must_use]
    pub fn get(&self, symbol: &SignatureSourceVariableSymbol) -> Option<&V> {
        self.buckets
            .get(&self.bucket(symbol))?
            .iter()
            .find(|(candidate, _)| candidate == symbol)
            .map(|(_, value)| value)
    }

    /// Replace only an equal typed symbol; a hash collision stays a separate row.
    pub fn insert(&mut self, symbol: SignatureSourceVariableSymbol, value: V) -> Option<V> {
        let hash = self.bucket(&symbol);
        let bucket = self.buckets.entry(hash).or_default();
        if let Some((_, previous)) = bucket
            .iter_mut()
            .find(|(candidate, _)| candidate == &symbol)
        {
            return Some(std::mem::replace(previous, value));
        }
        bucket.push((symbol, value));
        None
    }
}
