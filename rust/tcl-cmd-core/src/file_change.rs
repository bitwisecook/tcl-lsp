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

//! `file delete` and `file mkdir` over a host filesystem.

use tcl_dialect::TclVersion;
use tcl_platform::{Filesystem, HostError};

use crate::error::{CmdError, posix_error_code};
use crate::file_usage;

/// `file delete ?-force? ?--? ?name ...?`, with the words after `delete`.
///
/// Names before the one that fails stay deleted, and a name that is not there
/// is passed over.
///
/// # Errors
///
/// An unknown option, no name at all before Tcl 8.6, or a failed removal: a
/// directory that holds entries is only removed under `-force`.
pub fn delete(fs: &dyn Filesystem, words: &[&str], release: TclVersion) -> Result<(), CmdError> {
    let mut force = false;
    let mut names = words;
    while let [first, rest @ ..] = names {
        if !first.starts_with('-') {
            break;
        }
        names = rest;
        match *first {
            "--" => break,
            "-force" => force = true,
            other => return Err(unknown_option(other, release)),
        }
    }
    if names.is_empty() && !file_usage::admits_no_paths("delete", release) {
        let usage = file_usage::usage("delete", release).unwrap_or_default();
        return Err(CmdError::wrong_args(&usage));
    }
    for name in names {
        match fs.remove(name, force) {
            Ok(()) | Err(HostError::NotFound) => {}
            Err(error) => return Err(removal_error(name, &error, release)),
        }
    }
    Ok(())
}

/// `file mkdir ?name ...?`: each directory and the missing ones above it.
///
/// # Errors
///
/// The error of the first directory that cannot be made, naming the leading
/// part of the path that is in the way.
pub fn make_directories(
    fs: &dyn Filesystem,
    names: &[&str],
    release: TclVersion,
) -> Result<(), CmdError> {
    for name in names.iter().filter(|name| !name.is_empty()) {
        if let Err(error) = fs.create_dir_all(name) {
            let (at, error) =
                obstacle(fs, name).map_or((*name, error), |file| (file, HostError::AlreadyExists));
            let context = format!("can't create directory \"{at}\"");
            return Err(CmdError::host(&context, &error, release));
        }
    }
    Ok(())
}

/// The first leading part of `path` that exists and is not a directory.
fn obstacle<'a>(fs: &dyn Filesystem, path: &'a str) -> Option<&'a str> {
    path.match_indices('/')
        .map(|(at, _)| &path[..at])
        .chain([path])
        .filter(|part| !part.is_empty())
        .find(|part| fs.metadata(part).is_ok_and(|meta| !meta.is_dir))
}

fn unknown_option(word: &str, release: TclVersion) -> CmdError {
    if release < TclVersion::V8_6 {
        return CmdError::new(format!("bad option \"{word}\": should be -force or --"));
    }
    CmdError::lookup_index_bytes(
        format!("bad option \"{word}\": must be -force or --"),
        b"option",
        word.as_bytes(),
    )
}

/// Tcl says why a directory stays in its own words, and codes it as `EEXIST`.
fn removal_error(name: &str, error: &HostError, release: TclVersion) -> CmdError {
    let context = format!("error deleting \"{name}\"");
    let occupied = matches!(error, HostError::AlreadyExists)
        || error
            .posix()
            .is_some_and(|posix| posix.name() == Some("ENOTEMPTY"));
    if !occupied {
        return CmdError::host(&context, error, release);
    }
    let message = format!("{context}: directory not empty");
    match HostError::AlreadyExists.posix() {
        Some(posix) => CmdError::with_error_code_bytes(message, posix_error_code(&posix, release)),
        None => CmdError::new(message),
    }
}
