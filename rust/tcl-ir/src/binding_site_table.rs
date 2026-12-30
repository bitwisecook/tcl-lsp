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

//! The command binding sites of one lowered function, found by span.

use crate::Facts;
use crate::script::CommandBindingSite;
use rustc_hash::FxHashMap;
use std::sync::OnceLock;
use tcl_lexer::Span;

/// The command binding sites of one lowered function, in lowering order.
///
/// Reads as a slice. Consumers ask, for each statement, which sites share its
/// span; a long body holds as many sites as statements, so the answer comes
/// from an index, built on the first such question.
#[derive(Debug)]
pub struct CommandBindingSiteTable<F: Facts> {
    sites: Vec<CommandBindingSite<F>>,
    /// The positions of the sites with each span, ascending. Never part of
    /// the table's value, and dropped when a site may change.
    by_span: OnceLock<FxHashMap<Span, Vec<usize>>>,
}

impl<F: Facts> CommandBindingSiteTable<F> {
    /// The sites written at `span`, in lowering order.
    pub fn at_span(&self, span: Span) -> impl DoubleEndedIterator<Item = &CommandBindingSite<F>> {
        self.by_span
            .get_or_init(|| {
                let mut index = FxHashMap::<Span, Vec<usize>>::default();
                for (position, site) in self.sites.iter().enumerate() {
                    index.entry(site.span).or_default().push(position);
                }
                index
            })
            .get(&span)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|position| &self.sites[*position])
    }

    /// Add one site.
    pub fn push(&mut self, site: CommandBindingSite<F>) {
        if let Some(index) = self.by_span.get_mut() {
            index.entry(site.span).or_default().push(self.sites.len());
        }
        self.sites.push(site);
    }

    /// Remove every site.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

impl<F: Facts> Default for CommandBindingSiteTable<F> {
    fn default() -> Self {
        Vec::new().into()
    }
}

impl<F: Facts> From<Vec<CommandBindingSite<F>>> for CommandBindingSiteTable<F> {
    fn from(sites: Vec<CommandBindingSite<F>>) -> Self {
        Self {
            sites,
            by_span: OnceLock::new(),
        }
    }
}

impl<F: Facts> FromIterator<CommandBindingSite<F>> for CommandBindingSiteTable<F> {
    fn from_iter<I: IntoIterator<Item = CommandBindingSite<F>>>(sites: I) -> Self {
        sites.into_iter().collect::<Vec<_>>().into()
    }
}

impl<F: Facts> Extend<CommandBindingSite<F>> for CommandBindingSiteTable<F> {
    fn extend<I: IntoIterator<Item = CommandBindingSite<F>>>(&mut self, sites: I) {
        for site in sites {
            self.push(site);
        }
    }
}

impl<F: Facts> std::ops::Deref for CommandBindingSiteTable<F> {
    type Target = [CommandBindingSite<F>];

    fn deref(&self) -> &Self::Target {
        &self.sites
    }
}

impl<F: Facts> std::ops::DerefMut for CommandBindingSiteTable<F> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.by_span = OnceLock::new();
        &mut self.sites
    }
}

impl<'a, F: Facts> IntoIterator for &'a CommandBindingSiteTable<F> {
    type Item = &'a CommandBindingSite<F>;
    type IntoIter = std::slice::Iter<'a, CommandBindingSite<F>>;

    fn into_iter(self) -> Self::IntoIter {
        self.sites.iter()
    }
}

impl<F: Facts> Clone for CommandBindingSiteTable<F> {
    fn clone(&self) -> Self {
        self.sites.clone().into()
    }
}

impl<F: Facts> PartialEq for CommandBindingSiteTable<F> {
    fn eq(&self, other: &Self) -> bool {
        self.sites == other.sites
    }
}

impl<F: Facts> Eq for CommandBindingSiteTable<F> {}

impl<F: Facts> std::hash::Hash for CommandBindingSiteTable<F> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.sites.hash(state);
    }
}
