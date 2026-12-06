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

//! The script library each Tcl release ships, pinned and vendored under
//! `vendor/tcl_library/tcl<patchlevel>`, and the choice between it and the
//! library `TCL_LIBRARY` names.
//!
//! Every build knows each release's patchlevel and revision; a build with the
//! `embedded-library` feature also carries the files, which [`materialise`]
//! writes out through the host's [`Filesystem`] so the ordinary `source`,
//! `glob` and `package` machinery reads them.

use crate::{Filesystem, HostError};

/// One release's pinned script library.
#[derive(Debug)]
pub struct Library {
    patchlevel: &'static str,
    revision: &'static str,
    files: &'static [(&'static str, &'static [u8])],
}

// tcl-lsp-no-smoke-include
static LIBRARIES: &[Library] = include!(concat!(env!("OUT_DIR"), "/libraries.rs"));

/// The name of the file [`materialise`] writes last, once every library file
/// is in place.
const COMPLETE: &str = ".complete";

impl Library {
    /// The release's patchlevel, `9.1.0`.
    #[must_use]
    pub const fn patchlevel(&self) -> &'static str {
        self.patchlevel
    }

    /// The patchlevel, twelve characters of the upstream commit and twelve of
    /// the digest over the embedded files, as the manifest records it.
    #[must_use]
    pub const fn revision(&self) -> &'static str {
        self.revision
    }

    /// Each embedded file, by its path relative to the library directory;
    /// empty in a build without the `embedded-library` feature.
    #[must_use]
    pub const fn files(&self) -> &'static [(&'static str, &'static [u8])] {
        self.files
    }

    /// The release's `major.minor`.
    #[must_use]
    pub fn version(&self) -> &'static str {
        let mut parts = self.patchlevel.match_indices('.');
        match parts.nth(1) {
            Some((end, _)) => &self.patchlevel[..end],
            None => self.patchlevel,
        }
    }
}

/// Every vendored release library, oldest first.
#[must_use]
pub fn all() -> &'static [Library] {
    LIBRARIES
}

/// The library of a release named by `major.minor` or by its patchlevel.
#[must_use]
pub fn for_release(release: &str) -> Option<&'static Library> {
    LIBRARIES
        .iter()
        .find(|library| library.version() == release || library.patchlevel == release)
}

/// The Tcl release an `init.tcl` requires exactly (`package require -exact
/// tcl 9.1.0`), if it names one.
#[must_use]
pub fn named_release(init_tcl: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(init_tcl).ok()?;
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next() == Some("package")
            && words.next() == Some("require")
            && words.next() == Some("-exact")
            && words
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("tcl")))
        .then(|| words.next())
        .flatten()
    })
}

/// Which library a release initialises from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// The one `TCL_LIBRARY` names: its `init.tcl` names the selected release,
    /// or no release at all.
    Environment,
    /// The release's own pinned library. `displaced` is the release
    /// `TCL_LIBRARY`'s `init.tcl` named instead, when it named another.
    Pinned { displaced: Option<String> },
}

/// Choose between `TCL_LIBRARY` (`environment`) and the pinned library of the
/// release whose patchlevel is `patchlevel`.
#[must_use]
pub fn select(patchlevel: &str, environment: Option<&str>, fs: &dyn Filesystem) -> Selection {
    let Some(directory) = environment.filter(|directory| !directory.is_empty()) else {
        return Selection::Pinned { displaced: None };
    };
    let Ok(init) = fs.read(&format!("{directory}/init.tcl")) else {
        return Selection::Pinned { displaced: None };
    };
    let version = patchlevel
        .rsplit_once('.')
        .map_or(patchlevel, |(head, _)| head);
    match named_release(&init) {
        Some(named) if named != patchlevel && named != version => Selection::Pinned {
            displaced: Some(named.to_owned()),
        },
        _ => Selection::Environment,
    }
}

/// Write `library` under `base` (a per-user cache directory), unless an earlier
/// run already completed it, and return the library directory:
/// `<base>/<revision>/lib/tcl<major.minor>`.
///
/// The files are written to a staging directory named with `unique` and moved
/// into place whole, so a concurrent run never reads a half-written library.
///
/// # Errors
/// The host's refusal to create, write or move the files, or
/// [`HostError::Unsupported`] when this build embeds no files.
pub fn materialise(
    library: &Library,
    fs: &dyn Filesystem,
    base: &str,
    unique: &str,
) -> Result<String, HostError> {
    if library.files.is_empty() {
        return Err(HostError::Unsupported);
    }
    let relative = format!("lib/tcl{}", library.version());
    let root = format!("{base}/{}", library.revision);
    if fs.exists(&format!("{root}/{COMPLETE}")) {
        return Ok(format!("{root}/{relative}"));
    }
    let staging = format!("{root}.{unique}");
    let written = write_library(library, fs, &staging, &relative);
    let moved = written.and_then(|()| fs.rename(&staging, &root, false));
    match moved {
        Ok(()) => Ok(format!("{root}/{relative}")),
        Err(error) => {
            let _ = fs.remove(&staging, true);
            if fs.exists(&format!("{root}/{COMPLETE}")) {
                Ok(format!("{root}/{relative}"))
            } else {
                Err(error)
            }
        }
    }
}

fn write_library(
    library: &Library,
    fs: &dyn Filesystem,
    staging: &str,
    relative: &str,
) -> Result<(), HostError> {
    let directory = format!("{staging}/{relative}");
    for (path, bytes) in library.files {
        let target = format!("{directory}/{path}");
        if let Some((parent, _)) = target.rsplit_once('/') {
            fs.create_dir_all(parent)?;
        }
        fs.write(&target, bytes)?;
    }
    fs.write(
        &format!("{staging}/{COMPLETE}"),
        library.revision.as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_release_has_a_library_named_by_its_version_and_patchlevel() {
        let versions: Vec<_> = all().iter().map(Library::version).collect();
        assert_eq!(versions, ["8.4", "8.5", "8.6", "9.0", "9.1"]);
        for library in all() {
            assert!(std::ptr::eq(
                for_release(library.version()).expect("by version"),
                library
            ));
            assert!(std::ptr::eq(
                for_release(library.patchlevel()).expect("by patchlevel"),
                library
            ));
            assert!(
                library
                    .revision()
                    .starts_with(&format!("{}+", library.patchlevel()))
            );
        }
        assert!(for_release("8.3").is_none());
    }

    #[test]
    fn named_release_reads_the_exact_requirement_of_each_spelling() {
        assert_eq!(
            named_release(b"# c\npackage require -exact tcl 9.1.0\n"),
            Some("9.1.0")
        );
        assert_eq!(
            named_release(b"package require -exact Tcl 8.6.18\n"),
            Some("8.6.18")
        );
        assert_eq!(
            named_release(b"package require -exact Tcl 8.4\n"),
            Some("8.4")
        );
        assert_eq!(named_release(b"package require Tcl 8.4\n"), None);
        assert_eq!(named_release(b"tcl::InitAutoPath\n"), None);
    }

    /// Files by path; a directory exists once something is written under it.
    #[derive(Default)]
    struct MemFs {
        files: std::cell::RefCell<std::collections::BTreeMap<String, Vec<u8>>>,
        refuse_rename: bool,
    }

    impl Filesystem for MemFs {
        fn exists(&self, path: &str) -> bool {
            let prefix = format!("{path}/");
            self.files
                .borrow()
                .keys()
                .any(|file| file == path || file.starts_with(&prefix))
        }
        fn metadata(&self, _path: &str) -> Result<crate::Metadata, HostError> {
            Err(HostError::Unsupported)
        }
        fn read(&self, path: &str) -> Result<Vec<u8>, HostError> {
            self.files
                .borrow()
                .get(path)
                .cloned()
                .ok_or(HostError::NotFound)
        }
        fn write(&self, path: &str, data: &[u8]) -> Result<(), HostError> {
            self.files
                .borrow_mut()
                .insert(path.to_owned(), data.to_vec());
            Ok(())
        }
        fn read_dir(&self, _path: &str) -> Result<Vec<String>, HostError> {
            Err(HostError::Unsupported)
        }
        fn create_dir_all(&self, _path: &str) -> Result<(), HostError> {
            Ok(())
        }
        fn remove(&self, path: &str, _recursive: bool) -> Result<(), HostError> {
            let prefix = format!("{path}/");
            self.files
                .borrow_mut()
                .retain(|file, _| file != path && !file.starts_with(&prefix));
            Ok(())
        }
        fn rename(&self, source: &str, target: &str, _force: bool) -> Result<(), HostError> {
            if self.refuse_rename || self.exists(target) {
                return Err(HostError::AlreadyExists);
            }
            let prefix = format!("{source}/");
            let mut files = self.files.borrow_mut();
            let moved: Vec<_> = files
                .keys()
                .filter(|file| file.starts_with(&prefix))
                .cloned()
                .collect();
            for file in moved {
                let bytes = files.remove(&file).expect("listed");
                files.insert(format!("{target}/{}", &file[prefix.len()..]), bytes);
            }
            Ok(())
        }
    }

    const PINNED: Library = Library {
        patchlevel: "9.1.0",
        revision: "9.1.0+abc.def",
        files: &[
            ("init.tcl", b"package require -exact tcl 9.1.0\n"),
            ("tcltest/pkgIndex.tcl", b"# index\n"),
        ],
    };

    #[test]
    fn select_honours_only_a_library_of_the_selected_release() {
        let fs = MemFs::default();
        let pinned = |displaced: Option<&str>| Selection::Pinned {
            displaced: displaced.map(str::to_owned),
        };
        assert_eq!(select("9.1.0", None, &fs), pinned(None));
        assert_eq!(select("9.1.0", Some(""), &fs), pinned(None));
        assert_eq!(select("9.1.0", Some("/missing"), &fs), pinned(None));
        for (directory, init) in [
            ("/own", "package require -exact tcl 9.1.0\n"),
            ("/plain", "tcl::InitAutoPath\n"),
            ("/other", "package require -exact tcl 9.0.4\n"),
            ("/old", "package require -exact Tcl 8.4\n"),
        ] {
            fs.write(&format!("{directory}/init.tcl"), init.as_bytes())
                .expect("write");
        }
        assert_eq!(select("9.1.0", Some("/own"), &fs), Selection::Environment);
        assert_eq!(select("9.1.0", Some("/plain"), &fs), Selection::Environment);
        assert_eq!(select("9.1.0", Some("/other"), &fs), pinned(Some("9.0.4")));
        assert_eq!(select("8.4.20", Some("/old"), &fs), Selection::Environment);
        assert_eq!(select("8.6.18", Some("/old"), &fs), pinned(Some("8.4")));
    }

    #[test]
    fn materialise_writes_a_library_once_and_whole() {
        let fs = MemFs::default();
        let directory = materialise(&PINNED, &fs, "/cache", "1").expect("written");
        assert_eq!(directory, "/cache/9.1.0+abc.def/lib/tcl9.1");
        assert_eq!(
            fs.read(&format!("{directory}/tcltest/pkgIndex.tcl")),
            Ok(b"# index\n".to_vec())
        );
        assert!(!fs.exists("/cache/9.1.0+abc.def.1"), "staging moved away");

        // A completed library is reused, not rewritten.
        fs.write(&format!("{directory}/init.tcl"), b"kept")
            .expect("write");
        assert_eq!(
            materialise(&PINNED, &fs, "/cache", "2"),
            Ok(directory.clone())
        );
        assert_eq!(
            fs.read(&format!("{directory}/init.tcl")),
            Ok(b"kept".to_vec())
        );

        // A move that fails leaves no staging behind and reports the refusal.
        let refusing = MemFs {
            refuse_rename: true,
            ..MemFs::default()
        };
        assert_eq!(
            materialise(&PINNED, &refusing, "/cache", "3"),
            Err(HostError::AlreadyExists)
        );
        assert!(refusing.files.borrow().is_empty());

        let empty = Library {
            files: &[],
            ..PINNED
        };
        assert_eq!(
            materialise(&empty, &MemFs::default(), "/cache", "4"),
            Err(HostError::Unsupported)
        );
    }
}
