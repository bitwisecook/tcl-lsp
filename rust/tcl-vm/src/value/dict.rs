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

//! The dictionary representation of a [`Value`], and its changes in place as
//! `Tcl_DictObjPut` and `Tcl_DictObjRemove` make them.

use std::rc::Rc;

use tcl_cmd_core::key_index::KeyIndex;
use tcl_syntax::text::TclText;
use tcl_syntax::value::canonical_dict_slots;

use super::{IntRep, UNMEASURED, Value};
use crate::error::TclError;

/// The entries in insertion order, with the table that finds a key.
#[derive(Clone, Debug)]
pub(crate) struct DictRep {
    pub(super) pairs: Vec<(Value, Value)>,
    index: KeyIndex,
}

/// Why a change to a dictionary below a path of keys was refused.
pub(crate) enum DictPathError {
    /// A value on the path is not a dictionary.
    Parse(TclError),
    /// This key of the path is not in its dictionary.
    Missing(TclText),
}

/// A dictionary on the path of a change.
struct Level<'a> {
    value: &'a mut Value,
    /// The handles that the runtime itself holds; Tcl holds any further one.
    handles: usize,
    /// Whether Tcl would have copied the dictionary around this one.
    copied: bool,
}

impl DictRep {
    /// `pairs` repeats no key. `bucket_count` carries over the growth history
    /// of the table that this one replaces.
    fn new(pairs: Vec<(Value, Value)>, bucket_count: Option<usize>) -> Self {
        let mut index = KeyIndex::with_bucket_count(bucket_count);
        for (key, _) in &pairs {
            index.push(key.to_text().as_bytes());
        }
        Self { pairs, index }
    }

    fn position(&self, key: &TclText) -> Option<usize> {
        self.index
            .position(key.as_bytes(), |at| self.pairs[at].0.to_text() == *key)
    }

    fn get(&self, key: &TclText) -> Option<&Value> {
        self.position(key).map(|at| &self.pairs[at].1)
    }

    /// The value of `key`, which starts as an empty string.
    fn slot(&mut self, key: &Value) -> &mut Value {
        let text = key.to_text();
        let at = self.position(&text).unwrap_or_else(|| {
            self.index.push(text.as_bytes());
            self.pairs.push((key.clone(), Value::empty()));
            self.pairs.len() - 1
        });
        &mut self.pairs[at].1
    }

    /// Set the value of `key`.
    pub(crate) fn put(&mut self, key: &Value, value: Value) {
        *self.slot(key) = value;
    }

    /// Remove `key`, if it is there.
    pub(crate) fn remove(&mut self, key: &TclText) {
        if let Some(at) = self.position(key) {
            self.index.remove(key.as_bytes(), at);
            self.pairs.remove(at);
        }
    }
}

impl<'a> Level<'a> {
    /// The representation for a change, and the handles that the values in it
    /// then have. A value with other handles is replaced by its copy.
    fn change(self) -> Result<(&'a mut DictRep, usize, bool), TclError> {
        let rep = self.value.dict_rep()?;
        let copied = self.copied || Rc::strong_count(&self.value.0) > self.handles;
        let duplicate = Rc::get_mut(&mut self.value.0).is_none();
        if duplicate {
            let copy = DictRep {
                pairs: rep.pairs.clone(),
                index: if copied {
                    rep.index.copied()
                } else {
                    rep.index.clone()
                },
            };
            *self.value = Value::from_parts(None, IntRep::Dict(Rc::new(copy)));
        }
        drop(rep);
        let obj = Rc::get_mut(&mut self.value.0).expect("a value without other handles");
        *obj.string.get_mut() = None;
        obj.measure.set(UNMEASURED);
        obj.string_typed.set(false);
        let IntRep::Dict(rep) = obj.intrep.get_mut() else {
            unreachable!("dict_rep installs the dictionary representation");
        };
        Ok((Rc::make_mut(rep), if duplicate { 2 } else { 1 }, copied))
    }
}

impl Value {
    /// A dictionary value from pairs that repeat no key.
    #[must_use]
    pub(crate) fn dict(pairs: Vec<(Value, Value)>) -> Self {
        Self::dict_with_hash_bucket_count(pairs, None)
    }

    /// A dictionary value that keeps the source table's bucket count.
    #[must_use]
    pub(crate) fn dict_with_hash_bucket_count(
        pairs: Vec<(Value, Value)>,
        bucket_count: Option<usize>,
    ) -> Self {
        let rep = DictRep::new(pairs, bucket_count);
        Self::from_parts(None, IntRep::Dict(Rc::new(rep)))
    }

    /// The dictionary representation, which replaces a string's or a list's on
    /// first access.
    fn dict_rep(&self) -> Result<Rc<DictRep>, TclError> {
        if let IntRep::Dict(dict) = &*self.0.intrep.borrow() {
            return Ok(Rc::clone(dict));
        }
        let items = self.as_list()?;
        if items.len() % 2 != 0 {
            return Err(TclError::new("missing value to go with key"));
        }
        let (entries, _) = items.as_chunks::<2>();
        let keys: Vec<TclText> = entries.iter().map(|[key, _]| key.to_text()).collect();
        let pairs = canonical_dict_slots(keys.iter())
            .into_iter()
            .map(|(key, value)| (entries[key][0].clone(), entries[value][1].clone()))
            .collect();
        let rep = Rc::new(DictRep::new(pairs, None));
        // A list that repeats a key can only be read back from its string.
        if rep.pairs.len() < entries.len() {
            let _ = self.to_text();
        }
        *self.0.intrep.borrow_mut() = IntRep::Dict(Rc::clone(&rep));
        self.0.string_typed.set(false);
        Ok(rep)
    }

    /// The pairs of the dictionary, in insertion order.
    pub(crate) fn dict_pairs(&self) -> Result<Vec<(Value, Value)>, TclError> {
        Ok(self.dict_rep()?.pairs.clone())
    }

    /// The number of keys in the dictionary.
    pub(crate) fn dict_len(&self) -> Result<usize, TclError> {
        Ok(self.dict_rep()?.pairs.len())
    }

    /// The value of `key` in the dictionary.
    pub(crate) fn dict_lookup(&self, key: &TclText) -> Result<Option<Value>, TclError> {
        Ok(self.dict_rep()?.get(key).cloned())
    }

    /// The bucket count of the dictionary's hash table.
    pub(crate) fn dict_hash_bucket_count(&self) -> Result<usize, TclError> {
        Ok(self.dict_rep()?.index.bucket_count())
    }

    /// The last dictionary that exists on the path `keys`, and the keys that
    /// are left there.
    fn dict_walk<'k>(&self, keys: &'k [Value]) -> Result<(Value, &'k [Value]), TclError> {
        let mut node = self.clone();
        let mut left = keys;
        while let Some((key, rest)) = left.split_first() {
            let Some(next) = node.dict_lookup(&key.to_text())? else {
                break;
            };
            node = next;
            left = rest;
        }
        Ok((node, left))
    }

    /// The dictionary at the path `keys`, ready for a change, with every
    /// dictionary around it. Missing ones are created. The caller has checked
    /// the path with [`Value::dict_walk`], so nothing changes on an error.
    fn dict_at(&mut self, keys: &[Value], handles: usize) -> Result<&mut DictRep, TclError> {
        let mut level = Level {
            value: self,
            handles,
            copied: false,
        };
        for key in keys {
            let (rep, handles, copied) = level.change()?;
            level = Level {
                value: rep.slot(key),
                handles,
                copied,
            };
        }
        Ok(level.change()?.0)
    }

    /// Set the value at the path of `keys`, in place where no other handle
    /// than the runtime's own `handles` is left. The path is walked with a loop,
    /// because a script can make it any length.
    pub(crate) fn dict_put(
        &mut self,
        keys: &[Value],
        value: Value,
        handles: usize,
    ) -> Result<(), TclError> {
        let Some((last, path)) = keys.split_last() else {
            return Ok(());
        };
        let (node, left) = self.dict_walk(path)?;
        if left.is_empty() {
            node.dict_rep()?;
        }
        drop(node);
        self.dict_at(path, handles)?.put(last, value);
        Ok(())
    }

    /// Change the dictionary at the path of `keys`, all of which must exist.
    pub(crate) fn dict_change(
        &mut self,
        keys: &[Value],
        handles: usize,
        change: impl FnOnce(&mut DictRep),
    ) -> Result<(), DictPathError> {
        let (node, left) = self.dict_walk(keys).map_err(DictPathError::Parse)?;
        if let Some(missing) = left.first() {
            return Err(DictPathError::Missing(missing.to_text()));
        }
        node.dict_rep().map_err(DictPathError::Parse)?;
        drop(node);
        change(self.dict_at(keys, handles).map_err(DictPathError::Parse)?);
        Ok(())
    }

    /// Append `items` to the list at `key`, in place where nothing else holds
    /// it. The caller has checked that the value there is a list.
    pub(crate) fn dict_extend_list(
        &mut self,
        key: &Value,
        items: &[Value],
        handles: usize,
    ) -> Result<(), TclError> {
        let slot = self.dict_at(&[], handles)?.slot(key);
        if items.is_empty() {
            return Ok(());
        }
        if !slot.extend_list(items) {
            let mut list = (*slot.as_list()?).clone();
            list.extend_from_slice(items);
            *slot = Value::list(list);
        }
        Ok(())
    }
}
