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

//! The variable links (`upvar 0 x z`) a function's ordered scripts see.

use rustc_hash::FxHashMap;
use tcl_registry::frame_effect::FrameLevel;
use tcl_registry::{
    CommandRegistry, StateTransitions, Traits, VariableAliasTarget, VariableCellAliasTransition,
};

use crate::cfg::BlockId;
use crate::compilation_unit::FunctionUnit;
use crate::naming::{root_variable_spelling, split_element_ref};

/// What a linked local reaches.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Link {
    /// The place these scripts know by this name.
    Place(String),
    /// A place the source does not name, or one of several.
    Unknown,
}

/// The links of one frame, by local name.
#[derive(Clone, Default)]
pub(super) struct Links {
    /// The frame is the root one, where `x` and `::x` are one place.
    root: bool,
    links: FxHashMap<String, Link>,
}

impl Links {
    pub fn new(root: bool) -> Self {
        Self {
            root,
            ..Self::default()
        }
    }

    pub fn in_root_frame(&self) -> bool {
        self.root
    }

    /// The spelling `name` is kept under.
    pub fn spelling<'n>(&self, name: &'n str) -> &'n str {
        if self.root {
            root_variable_spelling(name)
        } else {
            name
        }
    }

    pub fn contains(&self, local: &str) -> bool {
        self.links.contains_key(local)
    }

    /// `name` as the place its link reaches, elements included.
    pub fn place(&self, name: &str) -> Option<String> {
        if let Some(Link::Place(place)) = self.links.get(name) {
            return Some(place.clone());
        }
        let (array, key) = split_element_ref(name)?;
        match self.links.get(array)? {
            Link::Place(place) if split_element_ref(place).is_none() => {
                Some(format!("{place}({key})"))
            }
            _ => None,
        }
    }

    /// Whether a write to `name` may reach a place no fact names.
    pub fn reaches_unknown(&self, name: &str) -> bool {
        let base = split_element_ref(name).map_or(name, |(array, _)| array);
        self.links.get(base) == Some(&Link::Unknown)
    }

    fn insert(&mut self, local: &str, link: Link) {
        // A link to `local` follows it to its new place.
        for held in self.links.values_mut() {
            if matches!(held, Link::Place(place) if place == local) {
                *held = link.clone();
            }
        }
        self.links.insert(local.to_owned(), link);
    }

    /// Records what `alias` links, and says whether the link is one to a
    /// place these scripts name.
    pub fn establish(
        &mut self,
        alias: &VariableCellAliasTransition,
        registry: &CommandRegistry,
    ) -> bool {
        let Some(local) = alias.local.literal() else {
            return false;
        };
        let local = self.spelling(local);
        match link_of(alias, self.root, registry) {
            Some(Link::Place(place)) => {
                let place = self.place(&place).unwrap_or(place);
                if place == local || self.reaches_unknown(&place) {
                    return false;
                }
                self.insert(local, Link::Place(place));
                true
            }
            Some(Link::Unknown) => {
                self.insert(local, Link::Unknown);
                false
            }
            None => {
                self.links.remove(local);
                false
            }
        }
    }

    /// Joins the links of another path, or of a script that may not have run.
    pub fn join(&mut self, other: &Self) {
        for (local, link) in &other.links {
            if self.links.get(local) != Some(link) {
                self.links.insert(local.clone(), Link::Unknown);
            }
        }
        for (local, link) in &mut self.links {
            if other.links.get(local) != Some(link) {
                *link = Link::Unknown;
            }
        }
    }

    /// Adds the links `other` makes after these.
    pub fn follow(&mut self, other: &Self) {
        for (local, link) in &other.links {
            let link = match link {
                Link::Place(place) => Link::Place(self.place(place).unwrap_or(place.clone())),
                Link::Unknown => Link::Unknown,
            };
            let link = match self.links.get(local) {
                Some(held) if *held != link => Link::Unknown,
                _ => link,
            };
            self.insert(local, link);
        }
    }

    /// The links whose place is in this frame.
    pub fn within_frame(&self) -> Self {
        let mut links = self.clone();
        links
            .links
            .retain(|_, link| !matches!(link, Link::Place(place) if place.starts_with("::")));
        links
    }

    /// Whether `fu` may write `place` through a link before statement `at`.
    pub fn may_have_written(
        &self,
        fu: &FunctionUnit,
        registry: &CommandRegistry,
        at: (BlockId, i32),
        place: &str,
    ) -> bool {
        let reaches = |link: &Link| match link {
            Link::Place(target) => {
                target == place
                    || [(target.as_str(), place), (place, target.as_str())]
                        .iter()
                        .any(|(element, array)| {
                            split_element_ref(element).is_some_and(|(base, _)| base == *array)
                        })
            }
            Link::Unknown => true,
        };
        self.links
            .iter()
            .filter(|(_, link)| reaches(link))
            .any(|(local, _)| written_before(fu, registry, at, local))
    }
}

fn link_of(
    alias: &VariableCellAliasTransition,
    root: bool,
    registry: &CommandRegistry,
) -> Option<Link> {
    let (level, variable) = match &alias.target {
        VariableAliasTarget::Global { variable } => (FrameLevel::Absolute(0), variable),
        VariableAliasTarget::CallerSelectedFrame { frame, variable } => {
            (frame.frame_level(registry)?, variable)
        }
        VariableAliasTarget::CurrentNamespace { .. } | VariableAliasTarget::Namespace { .. } => {
            return None;
        }
    };
    let global = level == FrameLevel::Absolute(0);
    if level == FrameLevel::Dynamic {
        return Some(Link::Unknown);
    }
    if !global && !level.is_current_frame() {
        return None;
    }
    let Some(name) = variable.literal() else {
        return Some(Link::Unknown);
    };
    Some(Link::Place(if root {
        root_variable_spelling(name).to_owned()
    } else if global && !name.starts_with("::") {
        format!("::{name}")
    } else {
        name.to_owned()
    }))
}

/// The links the statements of `fu` itself make, by where they stand.
pub(super) fn statement_links(
    fu: &FunctionUnit,
    registry: &CommandRegistry,
) -> Vec<((BlockId, i32), Links)> {
    let mut found = Vec::new();
    for block in crate::cell_reads::rpo(&fu.cfg) {
        let Some(body) = fu.cfg.blocks.get(&block) else {
            continue;
        };
        for (index, statement) in (0..).zip(&body.statements) {
            let Some(facts) = crate::var_escape::helpers::invocation_facts(statement, registry)
            else {
                continue;
            };
            if !facts.traits.contains(Traits::CREATES_SCOPE_ALIAS) {
                continue;
            }
            let mut links = Links::new(fu.cfg.in_root_frame());
            for alias in facts
                .state_transitions
                .declared()
                .into_iter()
                .flat_map(StateTransitions::variable_aliases)
            {
                links.establish(alias, registry);
            }
            if !links.links.is_empty() {
                found.push(((block, index), links));
            }
        }
    }
    found
}

/// Whether `at` may run after `earlier`.
pub(super) fn may_follow(earlier: (BlockId, i32), at: (BlockId, i32)) -> bool {
    earlier.0 != at.0 || at.1 < 0 || earlier.1 < at.1
}

/// Whether a statement that may run before `at` writes `local`, other than to
/// link it.
fn written_before(
    fu: &FunctionUnit,
    registry: &CommandRegistry,
    at: (BlockId, i32),
    local: &str,
) -> bool {
    let writes = |statement: &crate::ssa::SsaStatement| {
        statement.defs.keys().any(|&symbol| {
            let name = fu.ssa.var_name(symbol);
            split_element_ref(name).map_or(name, |(array, _)| array) == local
        }) && !crate::var_escape::helpers::invocation_facts(&statement.statement, registry)
            .is_some_and(|facts| facts.traits.contains(Traits::CREATES_SCOPE_ALIAS))
    };
    fu.ssa.blocks.iter().any(|(&block, body)| {
        (0..)
            .zip(&body.statements)
            .any(|(index, statement)| may_follow((block, index), at) && writes(statement))
    })
}
