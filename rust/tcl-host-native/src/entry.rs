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
//! Changes to directory entries: copies, links, owners, permissions and times.

use std::io;
use std::path::Path;

use tcl_platform::{CopyFailure, HostError};

/// Copies `source`, and all that it holds where it is a directory.
pub(crate) fn copy(source: &Path, target: &Path) -> Result<(), CopyFailure> {
    let meta = std::fs::symlink_metadata(source).map_err(|e| failure(source, &e))?;
    if !meta.is_dir() {
        return copy_leaf(source, target, &meta).map_err(|e| failure(target, &e));
    }
    std::fs::create_dir(target).map_err(|e| failure(target, &e))?;
    let made = resolved(target).map_err(|e| failure(target, &e))?;
    copy_tree(source, target, &made)?;
    copy_attributes(target, &meta).map_err(|e| failure(target, &e))
}

/// Copies what `source` holds into `target`, passing over the copy itself
/// where that lies inside the directory being copied.
fn copy_tree(source: &Path, target: &Path, root: &Path) -> Result<(), CopyFailure> {
    for entry in std::fs::read_dir(source).map_err(|e| failure(source, &e))? {
        let entry = entry.map_err(|e| failure(source, &e))?;
        let (from, to) = (entry.path(), target.join(entry.file_name()));
        let meta = std::fs::symlink_metadata(&from).map_err(|e| failure(&from, &e))?;
        if !meta.is_dir() {
            copy_leaf(&from, &to, &meta).map_err(|e| failure(&to, &e))?;
        } else if !resolved(&from).is_ok_and(|from| from == root) {
            std::fs::create_dir(&to).map_err(|e| failure(&to, &e))?;
            copy_tree(&from, &to, root)?;
            copy_attributes(&to, &meta).map_err(|e| failure(&to, &e))?;
        }
    }
    Ok(())
}

/// `path` with its links followed, or only made absolute where the system has no
/// such name for it.
fn resolved(path: &Path) -> io::Result<std::path::PathBuf> {
    std::fs::canonicalize(path).or_else(|_| std::path::absolute(path))
}

fn failure(path: &Path, error: &io::Error) -> CopyFailure {
    CopyFailure {
        path: path.to_string_lossy().into_owned(),
        error: HostError::from_io(error),
    }
}

fn copy_leaf(source: &Path, target: &Path, meta: &std::fs::Metadata) -> io::Result<()> {
    match std::fs::remove_file(target) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    if meta.is_symlink() {
        return link(target, &std::fs::read_link(source)?, false);
    }
    #[cfg(unix)]
    let done = copy_special(target, meta)?;
    #[cfg(not(unix))]
    let done = false;
    if !done {
        std::fs::copy(source, target)?;
    }
    copy_attributes(target, meta).inspect_err(|_| {
        let _ = std::fs::remove_file(target);
    })
}

/// Makes `target` the pipe or device that `meta` describes; false for a file.
#[cfg(unix)]
fn copy_special(target: &Path, meta: &std::fs::Metadata) -> io::Result<bool> {
    use nix::sys::stat::{Mode, SFlag, mknod};
    use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};

    let kind = meta.file_type();
    let kind = if kind.is_fifo() {
        SFlag::S_IFIFO
    } else if kind.is_char_device() {
        SFlag::S_IFCHR
    } else if kind.is_block_device() {
        SFlag::S_IFBLK
    } else {
        return Ok(false);
    };
    #[cfg(target_os = "linux")]
    let device = meta.rdev();
    #[cfg(not(target_os = "linux"))]
    let device = meta
        .rdev()
        .try_into()
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    mknod(target, kind, Mode::S_IRUSR | Mode::S_IWUSR, device)?;
    Ok(true)
}

#[cfg(unix)]
fn copy_attributes(target: &Path, meta: &std::fs::Metadata) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

    let mode = meta.mode() & 0o7777;
    let permit = |mode| std::fs::set_permissions(target, std::fs::Permissions::from_mode(mode));
    // Only the owner may keep the set-id bits.
    permit(mode).or_else(|_| permit(mode & !0o6000))?;
    set_times(target, Some(meta.atime()), Some(meta.mtime()))
}

#[cfg(not(unix))]
fn copy_attributes(target: &Path, meta: &std::fs::Metadata) -> io::Result<()> {
    if meta.is_dir() {
        return Ok(());
    }
    let mut times = std::fs::FileTimes::new();
    if let Ok(time) = meta.modified() {
        times = times.set_modified(time);
    }
    if let Ok(time) = meta.accessed() {
        times = times.set_accessed(time);
    }
    std::fs::OpenOptions::new()
        .write(true)
        .open(target)?
        .set_times(times)
}

/// The last element of `path` as its directory spells it, a link not followed.
#[cfg(any(windows, target_vendor = "apple"))]
pub(crate) fn stored_name(path: &Path) -> Option<String> {
    let given = path.file_name()?;
    let stored = if std::fs::symlink_metadata(path).ok()?.is_symlink() {
        let parent = path.parent().filter(|parent| *parent != Path::new(""));
        let names = std::fs::read_dir(parent.unwrap_or(Path::new("."))).ok()?;
        let wanted = given.to_string_lossy().to_lowercase();
        names
            .flatten()
            .map(|entry| entry.file_name())
            .find(|name| name.to_string_lossy().to_lowercase() == wanted)?
    } else {
        std::fs::canonicalize(path).ok()?.file_name()?.to_owned()
    };
    Some(stored.to_string_lossy().into_owned())
}

/// Makes the symbolic or hard `link` to `target`.
pub(crate) fn link(link: &Path, target: &Path, hard: bool) -> io::Result<()> {
    if hard {
        #[cfg(windows)]
        if target.is_dir() {
            return Err(io::ErrorKind::IsADirectory.into());
        }
        return std::fs::hard_link(target, link);
    }
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let from = link.parent().unwrap_or(link).join(target);
    #[cfg(windows)]
    return if from.is_dir() {
        // Tcl makes a junction, whose target is always an absolute name.
        std::os::windows::fs::symlink_dir(std::path::absolute(from)?, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    };
    #[cfg(not(any(unix, windows)))]
    Err(io::ErrorKind::Unsupported.into())
}

/// Makes an empty file or directory only this user can reach.
pub(crate) fn create_private(path: &str, directory: bool) -> io::Result<()> {
    if directory {
        #[cfg(unix)]
        return std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
            .create(path);
        #[cfg(not(unix))]
        return std::fs::create_dir(path);
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).map(drop)
}

#[cfg(unix)]
pub(crate) fn set_permissions(path: &str, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
pub(crate) fn set_permissions(_path: &str, _mode: u32) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(unix)]
pub(crate) fn set_owner(path: &str, owner: Option<u32>, group: Option<u32>) -> io::Result<()> {
    std::os::unix::fs::chown(path, owner, group)
}

#[cfg(not(unix))]
pub(crate) fn set_owner(_path: &str, _owner: Option<u32>, _group: Option<u32>) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Sets the times given, without opening the file.
#[cfg(unix)]
pub(crate) fn set_times<P: AsRef<Path>>(
    path: P,
    access: Option<i64>,
    modification: Option<i64>,
) -> io::Result<()> {
    use nix::sys::stat::{UtimensatFlags, utimensat};
    use nix::sys::time::{TimeSpec, TimeValLike as _};

    let time = |seconds: Option<i64>| seconds.map_or(TimeSpec::UTIME_OMIT, TimeSpec::seconds);
    utimensat(
        nix::fcntl::AT_FDCWD,
        path.as_ref(),
        &time(access),
        &time(modification),
        UtimensatFlags::FollowSymlink,
    )
    .map_err(io::Error::from)
}

#[cfg(not(unix))]
pub(crate) fn set_times<P: AsRef<Path>>(
    path: P,
    access: Option<i64>,
    modification: Option<i64>,
) -> io::Result<()> {
    use std::time::{Duration, UNIX_EPOCH};

    let time = |seconds: i64| {
        let distance = Duration::from_secs(seconds.unsigned_abs());
        if seconds < 0 {
            UNIX_EPOCH - distance
        } else {
            UNIX_EPOCH + distance
        }
    };
    let mut times = std::fs::FileTimes::new();
    if let Some(seconds) = access {
        times = times.set_accessed(time(seconds));
    }
    if let Some(seconds) = modification {
        times = times.set_modified(time(seconds));
    }
    let mut options = std::fs::OpenOptions::new();
    #[cfg(not(windows))]
    options.write(true);
    #[cfg(windows)]
    crate::windows::to_change_attributes(&mut options);
    options.open(path)?.set_times(times)
}
