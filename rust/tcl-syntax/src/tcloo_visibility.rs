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

//! Which `TclOO` methods an object or class offers to an external call.
//!
//! Every object and class can hold a record for a method name: a method, or
//! the mark that `export` or `unexport` leaves. The rules here are those of
//! `tclOOCall.c`, and depend on where each class sits in the hierarchy, not
//! only on the resolution order.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::Hash;

/// The classes directly above a class.
#[derive(Debug, Clone)]
pub struct TclooParents<K> {
    pub mixins: Vec<K>,
    pub superclasses: Vec<K>,
}

/// Where an external call of one method name finds implementations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TclooExternalReach<K: Eq + Hash> {
    /// The object's own method.
    pub object: bool,
    /// The classes whose method runs.
    pub classes: HashSet<K>,
}

/// The receiver of an external call.
#[derive(Debug, Clone, Copy)]
pub struct TclooReceiver<'a, K> {
    /// Whether the object's own record for the name is exported, if it has one.
    pub record: Option<bool>,
    pub mixins: &'a [K],
    pub class: K,
    /// From 9.0, methods of the object's mixins stay callable when the object
    /// unexports their name.
    pub unexport_spares_mixins: bool,
}

/// Follow an external call from `receiver`. `record` tells whether a class's
/// own record for the name is exported.
///
/// The first record on each path decides. An unexported one ends that path,
/// and an exported one opens everything above it.
pub fn tcloo_external_reach<K: Copy + Eq + Hash>(
    receiver: &TclooReceiver<'_, K>,
    parents: impl Fn(K) -> TclooParents<K>,
    record: impl Fn(K) -> Option<bool>,
) -> TclooExternalReach<K> {
    let hidden = receiver.record == Some(false);
    let known = receiver.record == Some(true);
    let mut pending = Vec::new();
    if !hidden || receiver.unexport_spares_mixins {
        pending.extend(receiver.mixins.iter().map(|mixin| (*mixin, known)));
    }
    if !hidden {
        pending.push((receiver.class, known));
    }
    let mut seen = HashSet::new();
    let mut classes = HashSet::new();
    while let Some((class, known)) = pending.pop() {
        if !seen.insert((class, known)) {
            continue;
        }
        let above = parents(class);
        pending.extend(above.mixins.into_iter().map(|mixin| (mixin, known)));
        let own = record(class);
        if !known && own == Some(false) {
            continue;
        }
        let known = known || own.is_some();
        if known {
            classes.insert(class);
        }
        pending.extend(above.superclasses.into_iter().map(|class| (class, known)));
    }
    TclooExternalReach {
        object: known,
        classes,
    }
}

/// The order in which the classes above `roots` are asked for method names:
/// the mixins of a class, the class, then its superclasses, each class once.
pub fn tcloo_listing_order<K: Copy + Eq + Hash>(
    roots: impl DoubleEndedIterator<Item = K>,
    parents: impl Fn(K) -> TclooParents<K>,
) -> Vec<K> {
    enum Step<K> {
        Enter(K),
        List(K),
    }
    let mut pending: Vec<_> = roots.rev().map(Step::Enter).collect();
    let mut entered = HashSet::new();
    let mut order = Vec::new();
    while let Some(step) = pending.pop() {
        match step {
            Step::List(class) => order.push(class),
            Step::Enter(class) => {
                if entered.insert(class) {
                    let above = parents(class);
                    pending.extend(above.superclasses.into_iter().rev().map(Step::Enter));
                    pending.push(Step::List(class));
                    pending.extend(above.mixins.into_iter().rev().map(Step::Enter));
                }
            }
        }
    }
    order
}

/// One record of a listing: a name, whether it is exported, and whether it is
/// a method rather than an export mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TclooMethodRecord<N> {
    pub name: N,
    pub exported: bool,
    pub implemented: bool,
}

/// The method names that `records`, in listing order, offer. The first record
/// of a name decides whether an external caller sees it.
pub fn tcloo_listed_methods<N: Ord>(
    records: impl IntoIterator<Item = TclooMethodRecord<N>>,
    external: bool,
) -> BTreeSet<N> {
    let mut names: BTreeMap<N, (bool, bool)> = BTreeMap::new();
    for record in records {
        names
            .entry(record.name)
            .and_modify(|(_, implemented)| *implemented |= record.implemented)
            .or_insert((record.exported || !external, record.implemented));
    }
    names
        .into_iter()
        .filter(|(_, (wanted, implemented))| *wanted && *implemented)
        .map(|(name, _)| name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `C` is a subclass of `B`, and mixes in `M`.
    fn parents(class: char) -> TclooParents<char> {
        let (mixins, superclasses) = match class {
            'C' => (vec!['M'], vec!['B']),
            _ => (vec![], vec![]),
        };
        TclooParents {
            mixins,
            superclasses,
        }
    }

    fn reach(record: Option<bool>, spares: bool, classes: &[(char, bool)]) -> (bool, String) {
        let receiver = TclooReceiver {
            record,
            mixins: &['X'],
            class: 'C',
            unexport_spares_mixins: spares,
        };
        let found = tcloo_external_reach(&receiver, parents, |class| {
            classes
                .iter()
                .find(|(name, _)| *name == class)
                .map(|(_, exported)| *exported)
        });
        let mut classes: Vec<_> = found.classes.into_iter().collect();
        classes.sort_unstable();
        (found.object, classes.into_iter().collect())
    }

    #[test]
    fn the_first_record_on_each_path_decides() {
        assert_eq!(reach(None, true, &[('C', true)]), (false, "BC".into()));
        assert_eq!(
            reach(None, true, &[('C', false), ('B', true)]),
            (false, String::new())
        );
        assert_eq!(
            reach(None, true, &[('M', true), ('C', false)]),
            (false, "M".into())
        );
        assert_eq!(
            reach(None, true, &[('M', false), ('B', true)]),
            (false, "B".into())
        );
    }

    #[test]
    fn the_object_opens_or_hides_everything_below_it() {
        assert_eq!(reach(Some(true), true, &[]), (true, "BCMX".into()));
        let mixed = [('X', true), ('C', true)];
        assert_eq!(reach(Some(false), true, &mixed), (false, "X".into()));
        assert_eq!(reach(Some(false), false, &mixed), (false, String::new()));
    }

    #[test]
    fn a_listing_follows_the_first_record() {
        assert_eq!(
            tcloo_listing_order(['C', 'B'].into_iter(), parents),
            ['M', 'C', 'B']
        );
        let record = |name, exported, implemented| TclooMethodRecord {
            name,
            exported,
            implemented,
        };
        let records = [
            record("a", true, false),
            record("b", false, true),
            record("a", false, true),
            record("b", true, true),
            record("c", true, false),
        ];
        assert_eq!(
            tcloo_listed_methods(records.clone(), true),
            ["a"].into_iter().collect()
        );
        assert_eq!(
            tcloo_listed_methods(records, false),
            ["a", "b"].into_iter().collect()
        );
    }
}
