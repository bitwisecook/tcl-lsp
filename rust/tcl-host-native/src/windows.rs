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

//! What `tclWinFile.c` and `tclWinInit.c` ask Windows.

use std::ffi::OsStr;
use std::fs::{File, Metadata, OpenOptions};
use std::io::ErrorKind;
use std::os::windows::ffi::OsStrExt as _;
use std::path::{Component, Path};

use tcl_platform::{Access, Env as _, HostError};

use crate::NativeEnv;

const S_IFLNK: u32 = 0o120_000;
const S_IFREG: u32 = 0o100_000;
const S_IFDIR: u32 = 0o040_000;
const S_IFCHR: u32 = 0o020_000;

/// What `Tcl_WinConvertError` makes of an error that `std` files elsewhere.
pub(crate) fn converted(error: &std::io::Error) -> Option<HostError> {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const ERROR_LOCK_VIOLATION: i32 = 33;
    const ERROR_INVALID_NAME: i32 = 123;
    match error.raw_os_error()? {
        ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION => Some(HostError::Permission),
        ERROR_INVALID_NAME => Some(HostError::NotFound),
        _ => None,
    }
}

/// `TclpSetVariables`: a `HOME` for a process that has none.
pub(crate) fn set_home(env: &NativeEnv) {
    if env.get("HOME").is_some() {
        return;
    }
    let part = |name| env.get(name).unwrap_or_default();
    let mut home = part("HOMEDRIVE") + &part("HOMEPATH");
    if home.is_empty() {
        home = part("USERPROFILE");
    }
    env.set("HOME", if home.is_empty() { "c:\\" } else { &home });
}

/// `GetLogicalDriveStrings`, a drive with no medium in it included.
pub(crate) fn volumes() -> Vec<String> {
    ('A'..='Z')
        .map(|letter| format!("{letter}:/"))
        .filter(|root| match std::fs::metadata(root) {
            Ok(_) => true,
            Err(error) => error.kind() != ErrorKind::NotFound,
        })
        .collect()
}

/// The last element of `path` as its directory lists it.
pub(crate) fn name_on_disk(path: &Path) -> Option<String> {
    let Some(Component::Normal(given)) = path.components().next_back() else {
        return None;
    };
    let text = |name: &OsStr| name.to_string_lossy().into_owned();
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_symlink()
        && let Ok(full) = std::fs::canonicalize(path)
    {
        return full.file_name().map(text);
    }
    let directory = match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => Path::new("."),
        Some(parent) => parent,
        None => return None,
    };
    let wanted = text(given).to_lowercase();
    std::fs::read_dir(directory)
        .ok()?
        .filter_map(|entry| Some(text(&entry.ok()?.file_name())))
        .find(|name| name.to_lowercase() == wanted)
}

/// `NativeAccess`, which opens a file to learn what the security settings
/// allow.
pub(crate) fn accessible(path: &Path, access: Access) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return is_device(path) && access != Access::Execute;
    };
    if meta.is_dir() {
        return access != Access::Read || std::fs::read_dir(path).is_ok();
    }
    let opens = |file: std::io::Result<File>| match file {
        Ok(_) => true,
        Err(error) => error.kind() != ErrorKind::PermissionDenied,
    };
    match access {
        Access::Read => opens(File::open(path)),
        Access::Write => {
            !meta.permissions().readonly() && opens(OpenOptions::new().write(true).open(path))
        }
        Access::Execute => is_program(path),
    }
}

/// Windows deletes such a link as it deletes a directory.
pub(crate) fn is_link_to_directory(meta: &Metadata) -> bool {
    use std::os::windows::fs::FileTypeExt as _;
    meta.file_type().is_symlink_dir()
}

/// What `DoRenameFile` does after Windows refused with `error`: an empty
/// directory gives way to another, and a directory that cannot move says why.
pub(crate) fn renamed_otherwise(
    source: &Path,
    target: &Path,
    error: HostError,
) -> Result<(), HostError> {
    let is_directory = |path| std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir());
    if !is_directory(source) {
        return Err(error);
    }
    let parts = |path| {
        let full = std::path::absolute(path).unwrap_or_default();
        let lower = full.to_string_lossy().to_lowercase();
        Path::new(&lower)
            .components()
            .map(|part| part.as_os_str().to_owned())
            .collect::<Vec<_>>()
    };
    let (from, to) = (parts(source), parts(target));
    if to.starts_with(&from) || from.len() <= 2 {
        return Err(HostError::Posix("EINVAL"));
    }
    if from.first() != to.first() {
        return Err(HostError::Posix("EXDEV"));
    }
    if !is_directory(target) {
        return Err(error);
    }
    std::fs::remove_dir(target).map_err(|e| crate::map_io(&e))?;
    std::fs::rename(source, target).map_err(|e| {
        let _ = std::fs::create_dir(target);
        crate::map_io(&e)
    })
}

/// `NativeIsExec`, by the name alone.
fn is_program(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["exe", "com", "cmd", "bat"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

/// `NativeStatMode`.
pub(crate) fn mode(path: &Path, meta: &Metadata) -> u32 {
    let mut mode = 0o444;
    if !meta.permissions().readonly() {
        mode |= 0o222;
    }
    if meta.is_symlink() {
        return mode | S_IFLNK;
    }
    if meta.is_dir() {
        return mode | S_IFDIR | 0o111;
    }
    if is_program(path) {
        mode |= 0o111;
    }
    mode | S_IFREG
}

/// `NativeDev`: the number of the drive `path` is on.
pub(crate) fn drive_number(path: &Path) -> u64 {
    let full = std::path::absolute(path).unwrap_or_default();
    match full.as_os_str().as_encoded_bytes() {
        [letter, b':', ..] if letter.is_ascii_alphabetic() => {
            u64::from(letter.to_ascii_lowercase() - b'a')
        }
        _ => 0,
    }
}

/// `WinIsReserved`: `nul`, `con`, `com1` and their like, in any directory.
/// The profile directory of `user`, the last element of which is the name.
pub(crate) fn user_home(user: &str) -> Option<String> {
    let profiles = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList")
        .ok();
    let paths = profiles.iter().flat_map(|profiles| {
        let users = profiles.keys().into_iter().flatten();
        users.filter_map(|id| profiles.open(id).ok()?.get_string("ProfileImagePath").ok())
    });
    std::env::var("USERPROFILE")
        .into_iter()
        .chain(paths)
        .find(|path| {
            let name = path.rsplit('\\').next().unwrap_or_default();
            !user.is_empty() && name.eq_ignore_ascii_case(user)
        })
        .map(|path| path.replace('\\', "/"))
}

/// The code page of the system, which a program without a manifest gets.
pub(crate) fn code_page() -> Option<u32> {
    windows_registry::LOCAL_MACHINE
        .open(r"SYSTEM\CurrentControlSet\Control\Nls\CodePage")
        .and_then(|key| key.get_string("ACP"))
        .ok()?
        .parse()
        .ok()
}

pub(crate) fn is_device(path: &Path) -> bool {
    let name = path.as_os_str();
    if name.encode_wide().count() > 5 {
        return false;
    }
    let name = name.to_string_lossy().to_ascii_lowercase();
    let name = name.strip_suffix(':').unwrap_or(&name);
    matches!(name, "nul" | "con" | "prn" | "aux")
        || matches!(
            name.strip_prefix("com")
                .or_else(|| name.strip_prefix("lpt")),
            Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        )
}

/// What `NativeStat` makes up for a device.
pub(crate) fn device_metadata() -> tcl_platform::Metadata {
    tcl_platform::Metadata {
        mode: S_IFCHR | 0o666,
        nlink: 1,
        ..tcl_platform::Metadata::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_has_no_directory() {
        for (name, device) in [
            ("nul", true),
            ("COM1:", true),
            ("com0", false),
            ("nul.c", false),
        ] {
            assert_eq!(is_device(Path::new(name)), device, "{name}");
        }
    }

    #[test]
    fn a_name_is_as_its_directory_lists_it() {
        let dir = std::env::temp_dir().join(format!("Tcl-Host-Case-{}", std::process::id()));
        std::fs::create_dir(&dir).expect("a directory");
        std::fs::write(dir.join("File.Txt"), "x").expect("a file");
        let found = name_on_disk(&dir.join("FILE.txt"));
        let directory = name_on_disk(Path::new(&dir.to_string_lossy().to_uppercase()));
        std::fs::remove_dir_all(&dir).expect("removed");
        assert_eq!(found.as_deref(), Some("File.Txt"));
        assert!(directory.is_some_and(|name| name.starts_with("Tcl-Host-Case")));
        assert_eq!(name_on_disk(Path::new("C:/")), None);
    }

    #[test]
    fn the_system_drive_is_a_volume() {
        assert!(volumes().contains(&"C:/".to_owned()));
    }
}
