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

//! The Finder's attributes, the resource fork and the immutable flag.

use std::os::macos::fs::MetadataExt as _;

use nix::sys::stat::FileFlag;
use rustix::fs::{XattrFlags, getxattr, setxattr};
use tcl_platform::{FinderFiles, HostError};

use crate::{map_io, native_path};

const INFO: &str = "com.apple.FinderInfo";

pub(crate) struct Finder;

fn resource_fork(path: &str) -> std::path::PathBuf {
    native_path(path).join("..namedfork/rsrc")
}

fn flags(path: &str) -> Result<FileFlag, HostError> {
    std::fs::metadata(native_path(path))
        .map(|meta| FileFlag::from_bits_retain(meta.st_flags()))
        .map_err(|error| map_io(&error))
}

impl FinderFiles for Finder {
    fn info(&self, path: &str) -> Result<[u8; 32], HostError> {
        let mut info = [0; 32];
        match getxattr(&*native_path(path), INFO, &mut info) {
            Ok(_) | Err(rustix::io::Errno::NOATTR | rustix::io::Errno::NOTSUP) => Ok(info),
            Err(error) => Err(map_io(&error.into())),
        }
    }

    fn set_info(&self, path: &str, info: &[u8; 32]) -> Result<(), HostError> {
        setxattr(&*native_path(path), INFO, info, XattrFlags::empty())
            .map_err(|error| map_io(&error.into()))
    }

    fn resource_fork_size(&self, path: &str) -> Result<u64, HostError> {
        match std::fs::metadata(resource_fork(path)) {
            Ok(meta) => Ok(meta.len()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(error) => Err(map_io(&error)),
        }
    }

    fn empty_resource_fork(&self, path: &str) -> Result<(), HostError> {
        std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(resource_fork(path))
            .map(drop)
            .map_err(|error| map_io(&error))
    }

    fn is_immutable(&self, path: &str) -> Result<bool, HostError> {
        Ok(flags(path)?.contains(FileFlag::UF_IMMUTABLE))
    }

    fn set_immutable(&self, path: &str, immutable: bool) -> Result<(), HostError> {
        let mut flags = flags(path)?;
        flags.set(FileFlag::UF_IMMUTABLE, immutable);
        nix::unistd::chflags(&*native_path(path), flags).map_err(|error| map_io(&error.into()))
    }
}
