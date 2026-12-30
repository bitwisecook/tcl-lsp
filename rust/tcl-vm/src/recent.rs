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

//! A map that forgets what was not asked for lately, for facts about script
//! texts. A loop can build a new text on every pass, so such a map needs a
//! limit.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;

/// The entries of one generation. A map holds at most two generations.
pub(crate) const GENERATION: usize = 2048;

/// The entries of the last two generations. A full young generation becomes the
/// old one, and an old entry that is asked for becomes young again.
pub(crate) struct Recent<K, V> {
    young: HashMap<K, V>,
    old: HashMap<K, V>,
}

impl<K, V> Default for Recent<K, V> {
    fn default() -> Self {
        Self {
            young: HashMap::new(),
            old: HashMap::new(),
        }
    }
}

impl<K: Hash + Eq, V: Clone> Recent<K, V> {
    pub(crate) fn get<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        if let Some(value) = self.young.get(key) {
            return Some(value.clone());
        }
        let (key, value) = self.old.remove_entry(key)?;
        self.insert(key, value.clone());
        Some(value)
    }

    pub(crate) fn insert(&mut self, key: K, value: V) {
        if self.young.len() >= GENERATION {
            self.old = std::mem::take(&mut self.young);
        }
        self.young.insert(key, value);
    }

    pub(crate) fn clear(&mut self) {
        self.young.clear();
        self.old.clear();
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.young.len() + self.old.len()
    }
}

#[cfg(test)]
mod tests {
    use super::{GENERATION, Recent};

    #[test]
    fn an_entry_in_use_stays_while_others_go() {
        let mut map = Recent::default();
        map.insert("kept".to_owned(), 0);
        for n in 1..=5 * GENERATION {
            map.insert(format!("text {n}"), n);
            assert_eq!(map.get("kept"), Some(0));
            assert!(map.len() <= 2 * GENERATION);
        }
        assert_eq!(map.get("text 1"), None);
        assert_eq!(
            map.get(format!("text {}", 5 * GENERATION).as_str()),
            Some(5 * GENERATION)
        );
        map.clear();
        assert_eq!(map.len(), 0);
    }
}
