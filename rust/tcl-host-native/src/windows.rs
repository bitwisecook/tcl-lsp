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
//! What Windows tells of an entry only through a handle or its attributes.

use std::collections::HashMap;
use std::os::windows::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use tcl_platform::Metadata;
use winapi_util::{Handle, file};

const READ_ONLY: u32 = 0x1;
const HIDDEN: u32 = 0x2;

/// The entry `path` as `NativeStat` describes it: the drive's number as its
/// device, and a mode made from its attributes and extension.
pub(crate) fn describe(path: &str, metadata: &std::fs::Metadata, entry: Metadata) -> Metadata {
    let executable = is_program(path);
    let kind = if entry.is_symlink {
        0o120_000
    } else if entry.is_dir {
        0o040_100
    } else {
        0o100_000
    };
    let write = if metadata.file_attributes() & READ_ONLY == 0 {
        0o200
    } else {
        0
    };
    let execute = if executable || entry.is_dir { 0o100 } else { 0 };
    let user = 0o400 | write | execute;
    let identity = identity(path, entry.is_symlink);
    Metadata {
        executable: executable || entry.is_dir,
        dev: device(path),
        ino: identity.map_or(0, |(index, _)| index),
        nlink: identity.map_or(1, |(_, links)| links),
        mode: kind | user | user >> 3 | user >> 6,
        atime_secs: seconds(metadata.accessed()),
        ctime_secs: seconds(metadata.created()),
        ..entry
    }
}

/// The index and number of links of the file `path`, or of the link itself.
fn identity(path: &str, link: bool) -> Option<(u64, u64)> {
    let handle = if link {
        let mut options = std::fs::OpenOptions::new();
        std::os::windows::fs::OpenOptionsExt::access_mode(&mut options, 0);
        std::os::windows::fs::OpenOptionsExt::custom_flags(
            &mut options,
            OPEN_REPARSE_POINT | BACKUP_SEMANTICS,
        );
        Handle::from_file(options.open(path).ok()?)
    } else {
        Handle::from_path_any(path).ok()?
    };
    let information = file::information(&handle).ok()?;
    Some((information.file_index(), information.number_of_links()))
}

const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const BACKUP_SEMANTICS: u32 = 0x0200_0000;

/// The access right to set times and attributes.
const WRITE_ATTRIBUTES: u32 = 0x100;

/// Makes `options` open a file or directory to set its times.
pub(crate) fn to_change_attributes(options: &mut std::fs::OpenOptions) {
    std::os::windows::fs::OpenOptionsExt::access_mode(options, WRITE_ATTRIBUTES);
    std::os::windows::fs::OpenOptionsExt::custom_flags(options, BACKUP_SEMANTICS);
}

/// The number of the drive `path` is on, 0 for `A:`.
fn device(path: &str) -> u64 {
    let absolute = std::path::absolute(path).unwrap_or_default();
    match absolute.to_string_lossy().as_bytes() {
        [drive, b':', ..] if drive.is_ascii_alphabetic() => {
            u64::from(drive.to_ascii_lowercase() - b'a')
        }
        _ => u64::from(u32::MAX),
    }
}

fn seconds(time: std::io::Result<SystemTime>) -> i64 {
    let since = time
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |since| {
        i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
    })
}

fn is_program(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|extension| {
        ["exe", "com", "cmd", "bat"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

/// Whether `path` has the hidden attribute, which a drive's root may carry
/// without being hidden.
pub(crate) fn is_hidden(path: &str) -> bool {
    let is_root = std::path::absolute(path).is_ok_and(|path| path.parent().is_none());
    !is_root
        && std::fs::symlink_metadata(path).is_ok_and(|entry| entry.file_attributes() & HIDDEN != 0)
}

/// The root of each drive there is.
pub(crate) fn volumes() -> Vec<String> {
    ('A'..='Z')
        .map(|drive| format!("{drive}:/"))
        .filter(|root| std::fs::symlink_metadata(root).is_ok())
        .collect()
}

/// `HOME`, or what stands in for it (`TclpSetVariables`).
pub(crate) fn home() -> Option<String> {
    let get = |name: &str| std::env::var(name).ok();
    get("HOME")
        .or_else(|| match (get("HOMEDRIVE"), get("HOMEPATH")) {
            (None, None) => None,
            (drive, path) => Some(drive.unwrap_or_default() + &path.unwrap_or_default()),
        })
        .filter(|home| !home.is_empty())
        .or_else(|| get("USERPROFILE").filter(|home| !home.is_empty()))
        .or_else(|| Some(r"c:\".to_owned()))
}

/// Names `PATH` and `COMSPEC` in capitals and sets `HOME`, as Tcl does for its
/// `env` array.
pub(crate) fn name_as_tcl_does(variables: &mut HashMap<String, String>) {
    for wanted in ["PATH", "COMSPEC"] {
        let name = variables
            .keys()
            .find(|name| name.eq_ignore_ascii_case(wanted));
        if let Some(name) = name.cloned()
            && let Some(value) = variables.remove(&name)
        {
            variables.insert(wanted.to_owned(), value);
        }
    }
    if let Some(home) = home() {
        variables.entry("HOME".to_owned()).or_insert(home);
    }
}

/// The program `exec` runs for `name` (`ApplicationType`): `name` itself, or
/// with `.com`, `.exe`, `.bat` or `.cmd` after it, in the working directory
/// where it has a directory of its own, else in each place Windows searches.
pub(crate) fn program(name: &str, path: Option<&str>) -> Option<PathBuf> {
    let native = name.replace('/', r"\");
    let mut directories = Vec::new();
    if native.contains('\\') {
        directories.push(PathBuf::from("."));
    } else {
        let own = std::env::current_exe().ok();
        directories.extend(own.and_then(|own| own.parent().map(Path::to_owned)));
        if std::env::var_os("NoDefaultCurrentDirectoryInExePath").is_none() {
            directories.push(PathBuf::from("."));
        }
        if let Some(windows) = std::env::var_os("SystemRoot").map(PathBuf::from) {
            directories.push(windows.join("system32"));
            directories.push(windows);
        }
        directories.extend(path.iter().flat_map(std::env::split_paths));
    }
    directories.iter().find_map(|directory| {
        ["", ".com", ".exe", ".bat", ".cmd"]
            .iter()
            .map(|extension| directory.join(format!("{native}{extension}")))
            .find(|file| file.is_file() && runs(file))
    })
}

/// Whether Windows can start `file`: its extension says so, or it starts as a
/// program does.
fn runs(file: &Path) -> bool {
    let is_image = || {
        let mut start = [0; 2];
        std::fs::File::open(file)
            .and_then(|mut file| std::io::Read::read_exact(&mut file, &mut start))
            .is_ok_and(|()| start == *b"MZ")
    };
    is_program(&file.to_string_lossy()) || is_image()
}
