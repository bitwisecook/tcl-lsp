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

//! Registration and release-pin identity of `package ifneeded` loaders.

use std::{collections::HashMap, rc::Rc};

use tcl_dialect::{TclVersion, package_version_key_for};

/// One package's versioned loaders. Entries retain registration order and
/// their first display spelling, with a direct index for active identities.
#[derive(Debug)]
pub struct PackageLoaders<L> {
    entries: Vec<Registration<L>>,
    active: HashMap<Rc<str>, usize>,
}

#[derive(Debug)]
struct Registration<L> {
    version: Rc<str>,
    loader: L,
    active: bool,
}

impl<L> Default for PackageLoaders<L> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            active: HashMap::new(),
        }
    }
}

impl<L> PackageLoaders<L> {
    /// Set a loader, preserving the first spelling and registration order
    /// when the version already identifies an active entry.
    pub fn register(&mut self, version: &str, loader: L, release: TclVersion) {
        let key = package_version_key_for(version, release);
        self.insert(Rc::from(version), loader, key);
    }

    fn insert(&mut self, version: Rc<str>, loader: L, key: Option<String>) {
        let active = key.is_some();
        if let Some(key) = key {
            if let Some(&index) = self.active.get(key.as_str()) {
                self.entries[index].loader = loader;
                return;
            }
            let key = if key == *version {
                Rc::clone(&version)
            } else {
                Rc::from(key)
            };
            self.active.insert(key, self.entries.len());
        }
        self.entries.push(Registration {
            version,
            loader,
            active,
        });
    }

    /// Find a loader as the current Tcl release interprets its version.
    #[must_use]
    pub fn get(&self, version: &str, release: TclVersion) -> Option<&L> {
        let key = package_version_key_for(version, release)?;
        Some(&self.entries[*self.active.get(key.as_str())?].loader)
    }

    /// List the active registrations in original order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &L)> {
        self.entries
            .iter()
            .filter(|entry| entry.active)
            .map(|entry| (entry.version.as_ref(), &entry.loader))
    }

    /// Rebuild access for the new pin while retaining registrations it cannot
    /// parse. Replaying only the recorded entries preserves their first
    /// spelling and makes the last equivalent loader win in the new release.
    pub fn repin(&mut self, release: TclVersion) {
        self.active.clear();
        for entry in std::mem::take(&mut self.entries) {
            let key = package_version_key_for(&entry.version, release);
            self.insert(entry.version, entry.loader, key);
        }
    }
}
