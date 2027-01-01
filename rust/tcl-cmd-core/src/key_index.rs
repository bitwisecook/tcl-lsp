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

//! The key table of a dictionary: positions in the caller's ordered entries.
//! Neither keys nor values are stored, so a dictionary holds each key once.

const EMPTY: u32 = u32::MAX;
/// Up to this many entries are searched in order, by hash.
const LINEAR: usize = 8;
/// Bucket count and load factor of `Tcl_HashTable`.
const TCL_BUCKETS: usize = 4;
const TCL_LOAD: usize = 3;

#[derive(Clone, Copy, Debug)]
struct Slot {
    hash: u32,
    position: u32,
}

const VACANT: Slot = Slot {
    hash: 0,
    position: EMPTY,
};

/// A hash table from keys to entry positions, in insertion order.
#[derive(Clone, Debug)]
pub struct KeyIndex {
    /// One slot for each entry while there are few, then an open-addressed
    /// table whose length is a power of two.
    slots: Vec<Slot>,
    len: usize,
    tcl_buckets: usize,
}

impl Default for KeyIndex {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            len: 0,
            tcl_buckets: TCL_BUCKETS,
        }
    }
}

/// FNV-1a, folded: the same in every run.
fn hash(key: &[u8]) -> u32 {
    let wide = key.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    let folded = wide ^ (wide >> 32);
    u32::try_from(folded & 0xffff_ffff).unwrap_or_default()
}

impl KeyIndex {
    /// An index that starts with the bucket count of another table's history.
    #[must_use]
    pub fn with_bucket_count(bucket_count: Option<usize>) -> Self {
        Self {
            tcl_buckets: bucket_count.unwrap_or_default().max(TCL_BUCKETS),
            ..Self::default()
        }
    }

    /// The index of a copied dictionary: its table grows anew from the live
    /// entries, as `DupDictInternalRep` fills one.
    #[must_use]
    pub fn copied(&self) -> Self {
        let mut tcl_buckets = TCL_BUCKETS;
        while self.len >= tcl_buckets * TCL_LOAD {
            tcl_buckets *= 4;
        }
        Self {
            slots: self.slots.clone(),
            len: self.len,
            tcl_buckets,
        }
    }

    /// `Tcl_HashTable.numBuckets`: it grows with the entries and never shrinks.
    #[must_use]
    pub fn bucket_count(&self) -> usize {
        self.tcl_buckets
    }

    fn is_table(&self) -> bool {
        self.slots.len() > LINEAR
    }

    fn home(&self, hash: u32) -> usize {
        hash as usize & (self.slots.len() - 1)
    }

    /// The position of `key`. `holds` compares it with the key at a position.
    pub fn position(&self, key: &[u8], holds: impl Fn(usize) -> bool) -> Option<usize> {
        let hash = hash(key);
        let matches = |slot: &Slot| {
            let position = slot.position as usize;
            (slot.hash == hash && holds(position)).then_some(position)
        };
        if self.is_table() {
            let (before, from) = self.slots.split_at(self.home(hash));
            from.iter()
                .chain(before)
                .take_while(|slot| slot.position != EMPTY)
                .find_map(matches)
        } else {
            self.slots.iter().find_map(matches)
        }
    }

    /// Record `key`, which the index does not hold, at the next position.
    ///
    /// # Panics
    /// When a dictionary would have 2^32 - 1 entries.
    pub fn push(&mut self, key: &[u8]) {
        let position = u32::try_from(self.len)
            .ok()
            .filter(|&position| position != EMPTY)
            .expect("a dictionary has fewer than 2^32 - 1 entries");
        let slot = Slot {
            hash: hash(key),
            position,
        };
        if self.slots.len() < LINEAR {
            self.slots.push(slot);
        } else {
            if (self.len + 1) * 4 > self.slots.len() * 3 {
                self.grow();
            }
            self.place(slot);
        }
        self.len += 1;
        if self.len >= self.tcl_buckets * TCL_LOAD {
            self.tcl_buckets *= 4;
        }
    }

    fn grow(&mut self) {
        let size = (self.slots.len() * 2).max(LINEAR * 2);
        let old = std::mem::replace(&mut self.slots, vec![VACANT; size]);
        for slot in old.into_iter().filter(|slot| slot.position != EMPTY) {
            self.place(slot);
        }
    }

    fn place(&mut self, slot: Slot) {
        let mut at = self.home(slot.hash);
        while self.slots[at].position != EMPTY {
            at = (at + 1) & (self.slots.len() - 1);
        }
        self.slots[at] = slot;
    }

    /// Forget `key` at `position`; the entries after it move down by one.
    pub fn remove(&mut self, key: &[u8], position: usize) {
        if self.is_table() {
            self.vacate(self.home(hash(key)), position);
        } else {
            self.slots.remove(position);
        }
        self.len -= 1;
        if position < self.len {
            // Without a branch, so that the compiler can use vector instructions.
            for slot in &mut self.slots {
                let at = slot.position;
                slot.position = at - u32::from(at as usize > position && at != EMPTY);
            }
        }
    }

    /// Empty the slot of `position` and close the gap in its probe sequence.
    fn vacate(&mut self, mut gap: usize, position: usize) {
        let mask = self.slots.len() - 1;
        while self.slots[gap].position as usize != position {
            gap = (gap + 1) & mask;
        }
        let mut at = gap;
        loop {
            at = (at + 1) & mask;
            let slot = self.slots[at];
            if slot.position == EMPTY {
                break;
            }
            let from_home = at.wrapping_sub(self.home(slot.hash)) & mask;
            if from_home >= at.wrapping_sub(gap) & mask {
                self.slots[gap] = slot;
                gap = at;
            }
        }
        self.slots[gap] = VACANT;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Model {
        keys: Vec<String>,
        index: KeyIndex,
    }

    impl Model {
        fn position(&self, key: &str) -> Option<usize> {
            self.index
                .position(key.as_bytes(), |at| self.keys[at] == key)
        }

        fn push(&mut self, key: String) {
            self.index.push(key.as_bytes());
            self.keys.push(key);
        }

        fn remove(&mut self, at: usize) {
            let key = self.keys.remove(at);
            self.index.remove(key.as_bytes(), at);
        }
    }

    #[test]
    fn positions_follow_insertions_and_removals() {
        let mut model = Model {
            keys: Vec::new(),
            index: KeyIndex::default(),
        };
        let mut random = 1_usize;
        for step in 0..4_000 {
            random = random.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
            let shrink = (step / 500) % 2 == 1;
            if !model.keys.is_empty() && (random >> 8).is_multiple_of(if shrink { 1 } else { 5 }) {
                model.remove((random >> 12) % model.keys.len());
            } else {
                model.push(format!("key{step}"));
            }
            if step % 37 == 0 {
                for (at, key) in model.keys.iter().enumerate() {
                    assert_eq!(model.position(key), Some(at), "{key} after {step} steps");
                }
                assert_eq!(model.position("absent"), None);
            }
        }
    }

    #[test]
    fn bucket_count_grows_as_tcl_does_and_never_shrinks() {
        let mut index = KeyIndex::default();
        for n in 0..11 {
            index.push(&[n]);
        }
        assert_eq!(index.bucket_count(), 4);
        index.push(&[11]);
        assert_eq!(index.bucket_count(), 16);
        index.remove(&[11], 11);
        assert_eq!(index.bucket_count(), 16);
        assert_eq!(index.copied().bucket_count(), 4);
    }
}
