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
//! The Windows registry, as `tclWinReg.c` uses it.

use tcl_platform::{Registry, RegistryKey, RegistryView, SystemError};
use windows_registry::{Key, Type};

const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_INVALID_HANDLE: i32 = 6;
const ERROR_NOT_SUPPORTED: i32 = 50;
const ERROR_BADKEY: i32 = 1010;

const KEY_QUERY_VALUE: u32 = 0x1;
const KEY_SET_VALUE: u32 = 0x2;
const KEY_ENUMERATE_SUB_KEYS: u32 = 0x8;
const DELETE: u32 = 0x1_0000;
const KEY_ALL_ACCESS: u32 = 0xF_003F;

/// [`Registry`] of this machine.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct NativeRegistry;

/// The system's text for an error, without the number that `std` adds.
fn system_error(code: i32) -> SystemError {
    let text = std::io::Error::from_raw_os_error(code).to_string();
    let suffix = format!(" (os error {code})");
    SystemError {
        code,
        message: text.strip_suffix(&suffix).unwrap_or(&text).to_owned(),
    }
}

/// The Windows number within an `HRESULT`.
fn reported(hresult: i32) -> SystemError {
    system_error(hresult & 0xFFFF)
}

/// `OpenSubKey`.
fn opened(key: RegistryKey<'_>, access: u32, create: bool) -> Result<Key, SystemError> {
    if key.host.is_some() {
        return Err(system_error(ERROR_NOT_SUPPORTED));
    }
    let root = match key.root {
        "HKEY_LOCAL_MACHINE" => windows_registry::LOCAL_MACHINE,
        "HKEY_USERS" => windows_registry::USERS,
        "HKEY_CLASSES_ROOT" => windows_registry::CLASSES_ROOT,
        "HKEY_CURRENT_USER" => windows_registry::CURRENT_USER,
        "HKEY_CURRENT_CONFIG" => windows_registry::CURRENT_CONFIG,
        _ => return Err(system_error(ERROR_INVALID_HANDLE)),
    };
    let mut options = root.options();
    options.access(access);
    match key.view {
        RegistryView::Own => {}
        RegistryView::Bits32 => {
            options.wow64_32();
        }
        RegistryView::Bits64 => {
            options.wow64_64();
        }
    }
    if create {
        options.create();
    }
    options
        .open(key.path)
        .map_err(|error| reported(error.code().0))
}

impl Registry for NativeRegistry {
    fn create(&self, key: RegistryKey<'_>) -> Result<(), SystemError> {
        opened(key, KEY_ALL_ACCESS, true).map(drop)
    }

    fn delete_key(&self, parent: RegistryKey<'_>, name: &str) -> Result<(), SystemError> {
        let access = KEY_ENUMERATE_SUB_KEYS | DELETE | KEY_QUERY_VALUE;
        let gone = |result: Result<(), SystemError>| match result {
            Err(error) if error.code == ERROR_FILE_NOT_FOUND => Ok(()),
            other => other,
        };
        let parent = match opened(parent, access, false) {
            Ok(parent) => parent,
            Err(error) => return gone(Err(error)),
        };
        // An empty name would empty the parent.
        if name.is_empty() {
            return Err(system_error(ERROR_BADKEY));
        }
        gone(
            parent
                .remove_tree(name)
                .map_err(|error| reported(error.code().0)),
        )
    }

    fn open(&self, key: RegistryKey<'_>, write: bool) -> Result<(), SystemError> {
        let access = if write {
            KEY_SET_VALUE
        } else {
            KEY_QUERY_VALUE
        };
        opened(key, access, false).map(drop)
    }

    fn delete_value(&self, key: RegistryKey<'_>, name: &str) -> Result<(), SystemError> {
        opened(key, KEY_SET_VALUE, false)?
            .remove_value(name)
            .map_err(|error| reported(error.code().0))
    }

    fn keys(&self, key: RegistryKey<'_>) -> Result<Vec<String>, SystemError> {
        let key = opened(key, KEY_QUERY_VALUE | KEY_ENUMERATE_SUB_KEYS, false)?;
        let names = key.keys().map_err(|error| reported(error.code().0))?;
        Ok(names.collect())
    }

    fn values(&self, key: RegistryKey<'_>) -> Result<Vec<String>, SystemError> {
        let key = opened(key, KEY_QUERY_VALUE, false)?;
        let values = key.values().map_err(|error| reported(error.code().0))?;
        Ok(values.map(|(name, _)| name).collect())
    }

    fn value(&self, key: RegistryKey<'_>, name: &str) -> Result<(u32, Vec<u8>), SystemError> {
        let value = opened(key, KEY_QUERY_VALUE, false)?
            .get_value(name)
            .map_err(|error| reported(error.code().0))?;
        Ok((value.ty().into(), value.to_vec()))
    }

    fn set_value(
        &self,
        key: RegistryKey<'_>,
        name: &str,
        kind: u32,
        data: &[u8],
    ) -> Result<(), SystemError> {
        opened(key, KEY_ALL_ACCESS, true)?
            .set_bytes(name, Type::from(kind), data)
            .map_err(|error| reported(error.code().0))
    }
}
