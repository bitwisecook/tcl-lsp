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

//! A string-keyed map whose copies share every part neither has changed.
//!
//! A command-binding walk copies its state at each branch and joins the copies
//! again, and most copies differ in a few names out of thousands. The map is
//! split into shards by key, each behind its own [`Arc`]: a write copies one
//! shard, and equality and join pass over the shards both sides still share.

use std::hash::{BuildHasher as _, Hash, Hasher};
use std::sync::Arc;

use rustc_hash::{FxBuildHasher, FxHashMap};

const SHARDS: usize = 64;

type Shard<V> = Arc<FxHashMap<String, V>>;

#[derive(Debug, Clone)]
pub(crate) struct ShardedMap<V> {
    /// [`SHARDS`] entries, or none while the map is empty.
    shards: Arc<Vec<Shard<V>>>,
    len: usize,
}

pub(crate) type ShardedSet = ShardedMap<()>;

impl<V> Default for ShardedMap<V> {
    fn default() -> Self {
        Self {
            shards: Arc::default(),
            len: 0,
        }
    }
}

fn shard_of(key: &str) -> usize {
    usize::from(FxBuildHasher.hash_one(key).to_be_bytes()[0]) % SHARDS
}

impl<V> ShardedMap<V> {
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn get(&self, key: &str) -> Option<&V> {
        self.shards.get(shard_of(key))?.get(key)
    }

    pub(crate) fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Every entry, in no particular order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.shards.iter().flat_map(|shard| shard.iter())
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &String> {
        self.iter().map(|(key, _)| key)
    }

    pub(crate) fn shares_all_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shards, &other.shards)
    }

    /// The shards the two maps do not share, as pairs; a side with no entries
    /// yields `None`.
    fn unshared<'a>(
        &'a self,
        other: &'a Self,
    ) -> impl Iterator<Item = (Option<&'a Shard<V>>, Option<&'a Shard<V>>)> {
        let shards = if self.shares_all_with(other) {
            0
        } else {
            SHARDS
        };
        (0..shards)
            .map(|at| (self.shards.get(at), other.shards.get(at)))
            .filter(|pair| !matches!(pair, (Some(a), Some(b)) if Arc::ptr_eq(a, b)))
    }
}

impl<V: PartialEq> ShardedMap<V> {
    /// The keys whose entries differ between the two maps, each once.
    pub(crate) fn differing_keys<'a>(
        &'a self,
        other: &'a Self,
    ) -> impl Iterator<Item = &'a String> {
        self.unshared(other).flat_map(|(ours, theirs)| {
            let changed =
                ours.into_iter()
                    .flat_map(|shard| shard.iter())
                    .filter(move |(key, value)| {
                        theirs.and_then(|shard| shard.get(*key)) != Some(*value)
                    });
            let added = theirs
                .into_iter()
                .flat_map(|shard| shard.iter())
                .filter(move |(key, _)| ours.is_none_or(|shard| !shard.contains_key(*key)));
            changed.chain(added).map(|(key, _)| key)
        })
    }
}

impl<V: Clone + PartialEq> ShardedMap<V> {
    /// Set one entry. Returns whether the map changed; an entry that already
    /// has this value copies nothing.
    pub(crate) fn insert(&mut self, key: String, value: V) -> bool {
        let at = shard_of(&key);
        if self.get(&key) == Some(&value) {
            return false;
        }
        let shards = Arc::make_mut(&mut self.shards);
        if shards.is_empty() {
            shards.resize_with(SHARDS, Arc::default);
        }
        let added = Arc::make_mut(&mut shards[at]).insert(key, value).is_none();
        self.len += usize::from(added);
        true
    }
}

impl ShardedSet {
    /// Add every name of `other`. Returns whether any was new.
    pub(crate) fn union(&mut self, other: &Self) -> bool {
        if self.len == 0 {
            self.clone_from(other);
            return self.len != 0;
        }
        let missing: Vec<String> = self
            .unshared(other)
            .flat_map(|(ours, theirs)| {
                theirs
                    .into_iter()
                    .flat_map(|shard| shard.keys())
                    .filter(move |key| ours.is_none_or(|shard| !shard.contains_key(*key)))
            })
            .cloned()
            .collect();
        let grew = !missing.is_empty();
        self.extend(missing);
        grew
    }
}

impl Extend<String> for ShardedSet {
    fn extend<T: IntoIterator<Item = String>>(&mut self, names: T) {
        for name in names {
            self.insert(name, ());
        }
    }
}

impl FromIterator<String> for ShardedSet {
    fn from_iter<T: IntoIterator<Item = String>>(names: T) -> Self {
        let mut set = Self::default();
        set.extend(names);
        set
    }
}

impl<V: PartialEq> PartialEq for ShardedMap<V> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len
            && self.unshared(other).all(|pair| match pair {
                (Some(ours), Some(theirs)) => ours == theirs,
                (one, other) => one.or(other).is_none_or(|shard| shard.is_empty()),
            })
    }
}

impl<V: Eq> Eq for ShardedMap<V> {}

impl<V: Hash> Hash for ShardedMap<V> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let mut entries: Vec<_> = self.iter().collect();
        entries.sort_unstable_by(|a, b| a.0.cmp(b.0));
        entries.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    fn numbered(range: std::ops::Range<u32>) -> ShardedMap<u32> {
        let mut map = ShardedMap::default();
        for n in range {
            assert!(map.insert(format!("::p{n}"), n));
        }
        map
    }

    #[test]
    fn a_write_copies_one_shard_and_leaves_the_original() {
        let original = numbered(0..500);
        let mut copy = original.clone();
        assert!(!copy.insert("::p7".to_owned(), 7));
        assert!(copy.shares_all_with(&original));

        assert!(copy.insert("::p7".to_owned(), 8));
        assert!(copy.insert("::new".to_owned(), 0));
        assert_eq!((original.len(), copy.len()), (500, 501));
        assert_eq!(
            (original.get("::p7"), copy.get("::p7")),
            (Some(&7), Some(&8))
        );
        assert!(!original.contains_key("::new"));
        assert!(original.unshared(&copy).count() <= 2);
        let mut differing: Vec<_> = original.differing_keys(&copy).collect();
        differing.sort();
        assert_eq!(differing, ["::new", "::p7"]);
    }

    #[test]
    fn maps_with_the_same_entries_are_equal_however_they_were_built() {
        let forwards = numbered(0..300);
        let mut backwards = ShardedMap::default();
        for n in (0..300).rev() {
            backwards.insert(format!("::p{n}"), n);
        }
        assert_eq!(forwards, backwards);
        assert_eq!(
            FxBuildHasher.hash_one(&forwards),
            FxBuildHasher.hash_one(&backwards)
        );
        assert_eq!(forwards.differing_keys(&backwards).count(), 0);
        backwards.insert("::p3".to_owned(), 0);
        assert_ne!(forwards, backwards);
        assert_ne!(ShardedMap::default(), forwards);
        assert_eq!(
            forwards
                .iter()
                .map(|(k, v)| (k.clone(), *v))
                .collect::<BTreeMap<_, _>>(),
            (0..300).map(|n| (format!("::p{n}"), n)).collect(),
        );
    }

    #[test]
    fn a_union_reports_whether_it_grew() {
        let names =
            |range: std::ops::Range<u32>| range.map(|n| n.to_string()).collect::<ShardedSet>();
        let mut set = names(0..100);
        assert!(!set.union(&names(20..60)));
        assert!(!set.union(&ShardedSet::default()));
        assert!(set.union(&names(90..150)));
        assert_eq!(set.len(), 150);
        assert_eq!(
            set.keys().cloned().collect::<BTreeSet<_>>(),
            (0..150).map(|n| n.to_string()).collect(),
        );
        let mut empty = ShardedSet::default();
        assert!(empty.union(&set) && empty.shares_all_with(&set));
    }
}
