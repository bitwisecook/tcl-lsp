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
//! A command-binding walk copies its state at each branch and each statement
//! and joins the copies again, and most copies differ in a few names out of
//! thousands. The map is a tree over the keys' hashes, each node behind its own
//! [`Arc`]: a write copies the nodes from the root to one leaf, and equality and
//! join pass over the nodes both sides still share.

use std::hash::{BuildHasher as _, Hash, Hasher};
use std::ops::ControlFlow;
use std::sync::Arc;

use rustc_hash::FxBuildHasher;

/// Children of a branch: one for each value of the next [`BITS`] of the hash.
const WIDTH: usize = 1 << BITS;
const BITS: u32 = 4;
/// A node holds its entries itself up to this many, unless the hash is used up.
const LEAF: usize = 8;
const DEPTH: u32 = u64::BITS / BITS;

#[derive(Debug)]
struct Entry<V> {
    key: String,
    value: V,
}

/// An entry behind the hash of its key.
#[derive(Debug)]
struct Hashed<V>(u64, Arc<Entry<V>>);

impl<V> Clone for Hashed<V> {
    fn clone(&self) -> Self {
        Self(self.0, Arc::clone(&self.1))
    }
}

/// What a node is depends only on the keys below it, so two maps with the same
/// keys have the same shape.
#[derive(Debug)]
enum Node<V> {
    Leaf(Vec<Hashed<V>>),
    Branch([Child<V>; WIDTH]),
}

type Child<V> = Option<Arc<Node<V>>>;

impl<V> Clone for Node<V> {
    fn clone(&self) -> Self {
        match self {
            Self::Leaf(entries) => Self::Leaf(entries.clone()),
            Self::Branch(children) => Self::Branch(children.clone()),
        }
    }
}

/// The child of a branch at `depth` that a key with this hash belongs to.
fn slot(hash: u64, depth: u32) -> usize {
    let bits = hash >> (u64::BITS - BITS * (depth + 1));
    usize::from(bits.to_le_bytes()[0]) % WIDTH
}

impl<V> Node<V> {
    fn get(&self, hash: u64, key: &str, mut depth: u32) -> Option<&Arc<Entry<V>>> {
        let mut node = self;
        loop {
            match node {
                Self::Leaf(entries) => {
                    return entries
                        .iter()
                        .find(|Hashed(at, entry)| *at == hash && entry.key == key)
                        .map(|Hashed(_, entry)| entry);
                }
                Self::Branch(children) => node = children[slot(hash, depth)].as_deref()?,
            }
            depth += 1;
        }
    }

    /// Set the entry of its key. Returns whether the key is new.
    fn insert(&mut self, new: Hashed<V>, depth: u32) -> bool {
        match self {
            Self::Branch(children) => {
                let child = &mut children[slot(new.0, depth)];
                if let Some(child) = child {
                    return Arc::make_mut(child).insert(new, depth + 1);
                }
                *child = Some(Arc::new(Self::Leaf(vec![new])));
                true
            }
            Self::Leaf(entries) => {
                let held = entries
                    .iter_mut()
                    .find(|held| held.0 == new.0 && held.1.key == new.1.key);
                if let Some(held) = held {
                    *held = new;
                    return false;
                }
                if entries.len() < LEAF || depth == DEPTH {
                    entries.push(new);
                    return true;
                }
                let entries = std::mem::take(entries);
                *self = Self::Branch(Default::default());
                for entry in entries.into_iter().chain([new]) {
                    self.insert(entry, depth);
                }
                true
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct SharedMap<V> {
    root: Child<V>,
    len: usize,
}

pub(crate) type SharedSet = SharedMap<()>;

impl<V> Clone for SharedMap<V> {
    fn clone(&self) -> Self {
        Self {
            root: self.root.clone(),
            len: self.len,
        }
    }
}

impl<V> Default for SharedMap<V> {
    fn default() -> Self {
        Self { root: None, len: 0 }
    }
}

/// The entries below some nodes.
struct Entries<'a, V> {
    nodes: Vec<&'a Node<V>>,
    leaf: std::slice::Iter<'a, Hashed<V>>,
}

impl<'a, V> Entries<'a, V> {
    fn below(node: Option<&'a Arc<Node<V>>>) -> Self {
        Self {
            nodes: node.map(Arc::as_ref).into_iter().collect(),
            leaf: [].iter(),
        }
    }
}

impl<'a, V> Iterator for Entries<'a, V> {
    type Item = &'a Hashed<V>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(entry) = self.leaf.next() {
                return Some(entry);
            }
            match self.nodes.pop()? {
                Node::Leaf(entries) => self.leaf = entries.iter(),
                Node::Branch(children) => self
                    .nodes
                    .extend(children.iter().rev().flatten().map(Arc::as_ref)),
            }
        }
    }
}

/// Visit each key whose entries the two nodes at `depth` do not share, with
/// what each side holds for it, until `visit` breaks.
fn unshared<'a, V, B>(
    ours: Option<&'a Arc<Node<V>>>,
    theirs: Option<&'a Arc<Node<V>>>,
    depth: u32,
    visit: &mut impl FnMut(Option<&'a Entry<V>>, Option<&'a Entry<V>>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    if let (Some(a), Some(b)) = (ours, theirs) {
        if Arc::ptr_eq(a, b) {
            return ControlFlow::Continue(());
        }
        if let (Node::Branch(a), Node::Branch(b)) = (&**a, &**b) {
            return a
                .iter()
                .zip(b)
                .try_for_each(|(a, b)| unshared(a.as_ref(), b.as_ref(), depth + 1, visit));
        }
    }
    for Hashed(hash, entry) in Entries::below(ours) {
        let other = theirs.and_then(|node| node.get(*hash, &entry.key, depth));
        if other.is_none_or(|other| !Arc::ptr_eq(entry, other)) {
            visit(Some(entry), other.map(Arc::as_ref))?;
        }
    }
    for Hashed(hash, entry) in Entries::below(theirs) {
        if ours.is_none_or(|node| node.get(*hash, &entry.key, depth).is_none()) {
            visit(None, Some(entry))?;
        }
    }
    ControlFlow::Continue(())
}

impl<V> SharedMap<V> {
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn get(&self, key: &str) -> Option<&V> {
        let root = self.root.as_ref()?;
        root.get(FxBuildHasher.hash_one(key), key, 0)
            .map(|entry| &entry.value)
    }

    pub(crate) fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Every entry, in no particular order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        Entries::below(self.root.as_ref()).map(|Hashed(_, entry)| (&entry.key, &entry.value))
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &String> {
        self.iter().map(|(key, _)| key)
    }

    /// Whether the two maps are copies neither of which has changed.
    pub(crate) fn shares_all_with(&self, other: &Self) -> bool {
        match (&self.root, &other.root) {
            (Some(ours), Some(theirs)) => Arc::ptr_eq(ours, theirs),
            (ours, theirs) => ours.is_none() && theirs.is_none(),
        }
    }

    /// [`unshared`] over the whole maps.
    fn unshared<'a, B>(
        &'a self,
        other: &'a Self,
        mut visit: impl FnMut(Option<&'a Entry<V>>, Option<&'a Entry<V>>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        unshared(self.root.as_ref(), other.root.as_ref(), 0, &mut visit)
    }

    /// The entries of the keys the two maps do not share, filtered by `keep`.
    fn unshared_keys<'a>(
        &'a self,
        other: &'a Self,
        keep: impl Fn(Option<&V>, Option<&V>) -> bool,
    ) -> Vec<&'a String> {
        let mut keys = Vec::new();
        let _ = self.unshared(other, |ours, theirs| {
            if keep(
                ours.map(|entry| &entry.value),
                theirs.map(|entry| &entry.value),
            ) {
                keys.extend(ours.or(theirs).map(|entry| &entry.key));
            }
            ControlFlow::<()>::Continue(())
        });
        keys
    }
}

impl<V: PartialEq> SharedMap<V> {
    /// The keys whose entries differ between the two maps, each once.
    pub(crate) fn differing_keys<'a>(
        &'a self,
        other: &'a Self,
    ) -> impl Iterator<Item = &'a String> {
        self.unshared_keys(other, |ours, theirs| ours != theirs)
            .into_iter()
    }

    /// Set one entry. Returns whether the map changed; an entry that already
    /// has this value copies nothing.
    pub(crate) fn insert(&mut self, key: String, value: V) -> bool {
        let hash = FxBuildHasher.hash_one(key.as_str());
        let held = self.root.as_ref().and_then(|root| root.get(hash, &key, 0));
        if held.is_some_and(|held| held.value == value) {
            return false;
        }
        let root = self
            .root
            .get_or_insert_with(|| Arc::new(Node::Leaf(Vec::new())));
        let entry = Hashed(hash, Arc::new(Entry { key, value }));
        self.len += usize::from(Arc::make_mut(root).insert(entry, 0));
        true
    }
}

/// The union of two nodes at `depth`, and how many names `theirs` adds. Every
/// part that is the same on a side is that side's own, `theirs` before `ours`,
/// so that a set joined again and again with a growing one shares its nodes.
fn united(ours: &Arc<Node<()>>, theirs: &Arc<Node<()>>, depth: u32) -> (Arc<Node<()>>, usize) {
    if Arc::ptr_eq(ours, theirs) {
        return (Arc::clone(theirs), 0);
    }
    if let (Node::Branch(a), Node::Branch(b)) = (&**ours, &**theirs) {
        let mut added = 0;
        let children: [Child<()>; WIDTH] = std::array::from_fn(|at| match (&a[at], &b[at]) {
            (Some(a), Some(b)) => {
                let (child, new) = united(a, b, depth + 1);
                added += new;
                Some(child)
            }
            (None, theirs) => {
                added += Entries::below(theirs.as_ref()).count();
                theirs.clone()
            }
            (ours, None) => ours.clone(),
        });
        let all_of = |side: &[Child<()>; WIDTH]| {
            children.iter().zip(side).all(|pair| match pair {
                (Some(child), Some(held)) => Arc::ptr_eq(child, held),
                (child, held) => child.is_none() && held.is_none(),
            })
        };
        let node = if all_of(b) {
            Arc::clone(theirs)
        } else if all_of(a) {
            Arc::clone(ours)
        } else {
            Arc::new(Node::Branch(children))
        };
        return (node, added);
    }
    let lacking = |node: &Arc<Node<()>>, from: &Arc<Node<()>>| -> Vec<Hashed<()>> {
        Entries::below(Some(from))
            .filter(|Hashed(hash, entry)| node.get(*hash, &entry.key, depth).is_none())
            .cloned()
            .collect()
    };
    let with = |node: &Arc<Node<()>>, more: Vec<Hashed<()>>| {
        let mut node = Arc::clone(node);
        for entry in more {
            Arc::make_mut(&mut node).insert(entry, depth);
        }
        node
    };
    let held = match &**ours {
        Node::Leaf(entries) => entries.len(),
        // A large side is not read for a small one.
        Node::Branch(_) => {
            let new = lacking(ours, theirs);
            let added = new.len();
            return (with(ours, new), added);
        }
    };
    let kept = lacking(theirs, ours);
    let all = Entries::below(Some(theirs)).count();
    let added = all + kept.len() - held;
    if added == 0 && !kept.is_empty() {
        return (Arc::clone(ours), 0);
    }
    (with(theirs, kept), added)
}

impl SharedSet {
    /// Add every name of `other`. Returns whether any was new. Where the names
    /// of `held` are known to be in this set, only the others are looked at.
    pub(crate) fn union(&mut self, other: &Self, held: Option<&Self>) -> bool {
        if let Some(held) = held {
            let before = self.len;
            let new = other.unshared_keys(held, |_, held| held.is_none());
            self.extend(new.into_iter().cloned());
            return self.len != before;
        }
        let added = match (&mut self.root, &other.root) {
            (_, None) => 0,
            (None, Some(_)) => {
                self.clone_from(other);
                self.len
            }
            (Some(ours), Some(theirs)) => {
                let added;
                (*ours, added) = united(ours, theirs, 0);
                self.len += added;
                added
            }
        };
        added != 0
    }
}

impl Extend<String> for SharedSet {
    fn extend<T: IntoIterator<Item = String>>(&mut self, names: T) {
        for name in names {
            self.insert(name, ());
        }
    }
}

impl FromIterator<String> for SharedSet {
    fn from_iter<T: IntoIterator<Item = String>>(names: T) -> Self {
        let mut set = Self::default();
        set.extend(names);
        set
    }
}

impl<V: PartialEq> PartialEq for SharedMap<V> {
    fn eq(&self, other: &Self) -> bool {
        let same = |ours: Option<&Entry<V>>, theirs: Option<&Entry<V>>| match (ours, theirs) {
            (Some(ours), Some(theirs)) if ours.value == theirs.value => ControlFlow::Continue(()),
            _ => ControlFlow::Break(()),
        };
        self.len == other.len && self.unshared(other, same).is_continue()
    }
}

impl<V: Eq> Eq for SharedMap<V> {}

impl<V: Hash> Hash for SharedMap<V> {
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

    fn numbered(range: std::ops::Range<u32>) -> SharedMap<u32> {
        let mut map = SharedMap::default();
        for n in range {
            assert!(map.insert(format!("::p{n}"), n));
        }
        map
    }

    fn nodes<V>(map: &SharedMap<V>) -> BTreeSet<*const Node<V>> {
        let mut found = BTreeSet::new();
        let mut left: Vec<_> = map.root.iter().collect();
        while let Some(node) = left.pop() {
            found.insert(Arc::as_ptr(node));
            if let Node::Branch(children) = &**node {
                left.extend(children.iter().flatten());
            }
        }
        found
    }

    #[test]
    fn a_write_copies_one_path_and_leaves_the_original() {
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
        let held = nodes(&original);
        let copied = nodes(&copy).difference(&held).count();
        assert!((1..=8).contains(&copied), "{copied} of {}", held.len());
        let mut differing: Vec<_> = original.differing_keys(&copy).collect();
        differing.sort();
        assert_eq!(differing, ["::new", "::p7"]);
    }

    #[test]
    fn maps_with_the_same_entries_are_equal_however_they_were_built() {
        let forwards = numbered(0..300);
        let mut backwards = SharedMap::default();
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
        assert_ne!(SharedMap::default(), forwards);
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
            |range: std::ops::Range<u32>| range.map(|n| n.to_string()).collect::<SharedSet>();
        let mut set = names(0..100);
        assert!(!set.union(&names(20..60), None));
        assert!(!set.union(&SharedSet::default(), None));
        assert!(set.union(&names(90..150), None));
        assert_eq!(set.len(), 150);
        assert_eq!(
            set.keys().cloned().collect::<BTreeSet<_>>(),
            (0..150).map(|n| n.to_string()).collect(),
        );
        let mut empty = SharedSet::default();
        assert!(empty.union(&set, None) && empty.shares_all_with(&set));
    }

    #[test]
    fn keys_with_one_hash_stay_apart() {
        for hash in [0, u64::MAX, 0x1234_5678_9abc_def0] {
            let mut root = Node::Leaf(Vec::new());
            let entry = |n: usize, value: usize| {
                let key = n.to_string();
                Hashed(hash, Arc::new(Entry { key, value }))
            };
            for n in 0..3 * LEAF {
                assert!(root.insert(entry(n, n), 0));
            }
            assert!(!root.insert(entry(5, 50), 0));
            for n in 0..3 * LEAF {
                let value = root.get(hash, &n.to_string(), 0).unwrap().value;
                assert_eq!(value, if n == 5 { 50 } else { n });
            }
            assert!(root.get(hash, "x", 0).is_none());
            assert!(root.get(!hash, "1", 0).is_none());
        }
    }

    /// Two histories of the same writes, one split off the other, against
    /// ordinary maps.
    #[test]
    fn forked_maps_match_ordinary_ones() {
        let mut seed = 7_u32;
        let mut random = |below: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % below
        };
        for size in [3, 12, 40, 900] {
            let mut sides = [(); 2].map(|()| (SharedMap::default(), BTreeMap::new()));
            for step in 0..4 * size {
                if step == size {
                    sides[1] = sides[0].clone();
                }
                let side = usize::from(step >= size && random(2) == 1);
                let (key, value) = (random(size).to_string(), random(3));
                let (map, plain) = &mut sides[side];
                let changed = plain.insert(key.clone(), value) != Some(value);
                assert_eq!(map.insert(key, value), changed);
            }
            let [(a, plain_a), (b, plain_b)] = &sides;
            for (map, plain) in &sides {
                assert_eq!(map.len(), plain.len());
                let entries: BTreeMap<_, _> = map.iter().map(|(k, v)| (k.clone(), *v)).collect();
                assert_eq!(&entries, plain);
            }
            assert_eq!(a == b, plain_a == plain_b);
            let differing: Vec<_> = a.differing_keys(b).cloned().collect();
            let expected: BTreeSet<_> = (0..size)
                .map(|n| n.to_string())
                .filter(|key| plain_a.get(key) != plain_b.get(key))
                .collect();
            assert_eq!(differing.len(), expected.len());
            assert_eq!(differing.into_iter().collect::<BTreeSet<_>>(), expected);

            let names = |map: &SharedMap<u32>| map.keys().cloned().collect::<SharedSet>();
            let (mut all, b) = (names(a), names(b));
            let grows = b.keys().any(|key| !all.contains_key(key));
            assert_eq!(all.union(&b, None), grows);
            assert!(b.keys().all(|key| all.contains_key(key)));
            assert!(a.keys().all(|key| all.contains_key(key)));
            assert_eq!(all.len(), all.iter().count());
            let expected = plain_a.keys().chain(plain_b.keys());
            assert_eq!(all.len(), expected.collect::<BTreeSet<_>>().len());
            let whole = all.clone();
            assert!(!all.union(&b, None));
            assert_eq!(all, whole);
            let mut beside = names(a);
            assert_eq!(beside.union(&b, Some(&names(a))), grows);
            assert_eq!(beside, whole);
            let mut part = b.clone();
            part.union(&whole, None);
            assert!(part.shares_all_with(&whole));
        }
    }
}
