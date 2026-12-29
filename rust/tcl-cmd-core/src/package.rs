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
use tcl_platform::Env;

use crate::error::CmdError;
use crate::path::{self, PathReading};

/// The variables `tcl::InitAutoPath` reads, and the executable's path.
#[derive(Debug, Default, Clone, Copy)]
pub struct AutoPathSources<'a> {
    /// `auto_path`, where it is set.
    pub auto_path: Option<&'a str>,
    /// `env(TCLLIBPATH)`, read only where `auto_path` is not set.
    pub tcllibpath: Option<&'a str>,
    /// `tcl_library`.
    pub library: Option<&'a str>,
    /// `info nameofexecutable`; empty where there is none.
    pub executable: &'a str,
    /// `tcl_pkgPath`; one that is not a list adds nothing.
    pub package_path: Option<&'a str>,
}

/// The `auto_path` that 9.1's `tcl::InitAutoPath` sets in a trusted
/// interpreter (`InitAutoPathObjCmd`, `tclInterp.c`).
///
/// # Errors
///
/// Where `auto_path` or `env(TCLLIBPATH)` is not a list.
pub fn initial_auto_path(
    sources: &AutoPathSources<'_>,
    release: TclVersion,
    env: &dyn Env,
) -> Result<String, CmdError> {
    let split = |list: &str| -> Result<Vec<String>, CmdError> {
        let elements =
            tcl_syntax::list::split_list(list).map_err(|error| CmdError::list(error, list))?;
        Ok(elements.into_iter().map(Into::into).collect())
    };
    let reading = PathReading::of_release(release);
    let parent =
        |name: &str| String::from_utf8_lossy(&path::dirname(name.as_bytes(), reading)).into_owned();
    let mut directories = Vec::new();
    let add = |directory: String, directories: &mut Vec<String>| {
        if !directories.contains(&directory) {
            directories.push(directory);
        }
    };
    if let Some(current) = sources.auto_path {
        directories = split(current)?;
    } else if let Some(listed) = sources.tcllibpath {
        for name in split(listed)? {
            if let Ok(expanded) = path::tilde_expand(name.as_bytes(), release, env) {
                add(
                    String::from_utf8_lossy(&expanded).into_owned(),
                    &mut directories,
                );
            }
        }
    }
    if let Some(library) = sources.library {
        add(library.to_owned(), &mut directories);
        add(parent(library), &mut directories);
    }
    if !sources.executable.is_empty() {
        let beside = path::join(
            &[parent(&parent(sources.executable)).as_str(), "lib"],
            reading,
        );
        add(
            String::from_utf8_lossy(&beside).into_owned(),
            &mut directories,
        );
    }
    for directory in sources
        .package_path
        .map_or(Ok(Vec::new()), split)
        .unwrap_or_default()
    {
        add(directory, &mut directories);
    }
    Ok(tcl_syntax::list::join_list(directories))
}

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
    bootstrap: bool,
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
        self.insert(Rc::from(version), loader, key, false);
    }

    /// Seed a release's built-in loader while preserving explicit registrations.
    pub fn register_bootstrap(&mut self, version: &str, loader: L, release: TclVersion) {
        let key = package_version_key_for(version, release);
        self.insert(Rc::from(version), loader, key, true);
    }

    fn insert(&mut self, version: Rc<str>, loader: L, key: Option<String>, bootstrap: bool) {
        let active = key.is_some();
        if let Some(key) = key {
            if let Some(&index) = self.active.get(key.as_str()) {
                if !bootstrap {
                    self.entries[index].loader = loader;
                    self.entries[index].bootstrap = false;
                }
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
            bootstrap,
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

    /// Whether any registrations remain, including dormant ones.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Rebuild explicit registrations for the new pin and discard the old
    /// release's bootstrap loaders. Replaying the entries retains registrations
    /// the new release cannot parse and preserves the first spelling when the
    /// last equivalent loader wins.
    pub fn repin(&mut self, release: TclVersion) {
        self.active.clear();
        for entry in std::mem::take(&mut self.entries)
            .into_iter()
            .filter(|entry| !entry.bootstrap)
        {
            let key = package_version_key_for(&entry.version, release);
            self.insert(entry.version, entry.loader, key, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AutoPathSources, initial_auto_path};
    use tcl_dialect::TclVersion;
    use tcl_platform::{Env, HostError};

    struct Home;

    impl Env for Home {
        fn get(&self, key: &str) -> Option<String> {
            (key == "HOME").then(|| "/root".to_owned())
        }
        fn set(&self, _: &str, _: &str) {}
        fn unset(&self, _: &str) {}
        fn vars(&self) -> Vec<(String, String)> {
            Vec::new()
        }
        fn cwd(&self) -> Result<String, HostError> {
            Ok("/tmp".to_owned())
        }
        fn chdir(&self, _: &str) -> Result<(), HostError> {
            Ok(())
        }
    }

    fn built(sources: AutoPathSources<'_>) -> Result<String, String> {
        initial_auto_path(&sources, TclVersion::V9_1, &Home)
            .map_err(crate::error::CmdError::into_message)
    }

    #[test]
    fn auto_path_starts_from_the_environment_and_lists_each_directory_once() {
        let sources = AutoPathSources {
            auto_path: None,
            tcllibpath: Some("/x ~/lib ~nobody/lib /x {/a b}"),
            library: Some("/opt/tcl/library"),
            executable: "/opt/tcl/bin/tclsh9.1",
            package_path: Some("/opt/tcl /usr/local/lib"),
        };
        assert_eq!(
            built(sources).as_deref(),
            Ok("/x /root/lib {/a b} /opt/tcl/library /opt/tcl /opt/tcl/lib /usr/local/lib")
        );
    }

    #[test]
    fn an_auto_path_that_is_set_keeps_its_words_and_leaves_the_environment_out() {
        let sources = AutoPathSources {
            auto_path: Some("/one /one"),
            tcllibpath: Some("/x"),
            library: Some("/one"),
            executable: "",
            package_path: Some("{bad"),
        };
        assert_eq!(built(sources).as_deref(), Ok("/one /one /"));
        let bad = AutoPathSources {
            auto_path: Some("{bad"),
            ..AutoPathSources::default()
        };
        assert_eq!(built(bad), Err("unmatched open brace in list".to_owned()));
    }
}
