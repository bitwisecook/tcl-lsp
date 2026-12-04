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

//! Conservative caller-source effects for local storage and SSA escape analysis.

use super::{CallerAliasSelection, caller_alias_selection};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::hash::BuildHasher;
use tcl_core_types::BodyFrameId;
use tcl_registry::{CallerFrameSelection, FrameLevel, VariableCellAliasTransition};

/// The caller variable an alias may expose a local to.
pub enum CallerSource<'a> {
    /// No caller variable: the alias stays in the local frame.
    None,
    /// A caller frame the source does not state.
    DynamicFrame,
    /// A caller variable whose name the source does not state.
    DynamicName,
    /// The caller variable named literally.
    Literal(&'a str),
}

/// One alias transition as an escape: the local it binds and the caller
/// variable it may expose.
pub struct AliasEscape<'a> {
    /// The local name, when the source states it.
    pub local: Option<&'a str>,
    /// The caller variable the local may alias.
    pub source: CallerSource<'a>,
}

impl<'a> AliasEscape<'a> {
    /// The escape an alias transition makes, reading a caller frame level with
    /// `parse_level`.
    pub fn from_transition(
        alias: &'a VariableCellAliasTransition,
        parse_level: impl FnOnce(&CallerFrameSelection, &str) -> Option<FrameLevel>,
    ) -> Self {
        let local = alias.local.literal();
        let source = match caller_alias_selection(&alias.target, parse_level) {
            CallerAliasSelection::Other
            | CallerAliasSelection::Selected(
                FrameLevel::Relative(0) | FrameLevel::Absolute(0),
                _,
            ) => CallerSource::None,
            CallerAliasSelection::Dynamic => CallerSource::DynamicFrame,
            // The escape projection retains invalid or unplaceable levels
            // conservatively, independently of the CFG's selected writes.
            CallerAliasSelection::Selected(_, name) | CallerAliasSelection::Invalid(name) => {
                name.map_or(CallerSource::DynamicName, CallerSource::Literal)
            }
        };
        Self { local, source }
    }
}

/// The caller names a body may expose its locals to.
#[derive(Clone)]
pub struct EscapeFrameSources {
    /// The literal caller names.
    pub names: BTreeSet<String>,
    /// Whether some exposed name or frame is not stated.
    pub unbounded: bool,
}

/// Flow caller-source escapes to every transitive caller. Even when an
/// ordinary call shifts the exact target frame, local storage keeps the
/// conservative set of names that may have to be spilled across the chain.
#[must_use]
pub fn transitive_escape_frame_sources<S: BuildHasher, T: BuildHasher>(
    mut effects: HashMap<BodyFrameId, EscapeFrameSources, S>,
    callees: &HashMap<BodyFrameId, HashSet<BodyFrameId, T>, T>,
) -> HashMap<BodyFrameId, EscapeFrameSources, S> {
    let mut reverse_edges: HashMap<_, Vec<_>> = HashMap::new();
    for (&caller, targets) in callees {
        for &callee in targets {
            reverse_edges.entry(callee).or_default().push(caller);
        }
    }
    let mut worklist: VecDeque<_> = effects.keys().copied().collect();
    let mut queued: HashSet<_> = effects.keys().copied().collect();
    while let Some(id) = worklist.pop_front() {
        queued.remove(&id);
        let current = effects[&id].clone();
        for caller in reverse_edges.get(&id).into_iter().flatten() {
            let next = effects.get_mut(caller).expect("caller in summaries");
            let prior = (next.names.len(), next.unbounded);
            next.names.extend(current.names.iter().cloned());
            next.unbounded |= current.unbounded;
            if prior != (next.names.len(), next.unbounded) && queued.insert(*caller) {
                worklist.push_back(*caller);
            }
        }
    }
    effects
}
