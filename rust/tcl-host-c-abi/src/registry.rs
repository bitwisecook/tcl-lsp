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

//! The registry of the Windows this program runs on.

use std::ptr::{null, null_mut};

use tcl_platform::registry::{
    Registry, RegistryError, RegistryFailure, RegistryKey, RegistryRoot, RegistryView,
};
use windows_sys::Win32::Foundation::{ERROR_BADKEY, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_CONFIG, HKEY_CURRENT_USER, HKEY_DYN_DATA,
    HKEY_LOCAL_MACHINE, HKEY_PERFORMANCE_DATA, HKEY_USERS, KEY_ALL_ACCESS, KEY_ENUMERATE_SUB_KEYS,
    KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_32KEY, KEY_WOW64_64KEY, REG_OPTION_NON_VOLATILE,
    RegCloseKey, RegConnectRegistryW, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW,
    RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};

/// The access right to remove a key.
const DELETE: u32 = 0x0001_0000;

/// The longest name of a key or value, with its zero.
const LONGEST_NAME: usize = 16_384;

pub struct NativeRegistry;

impl Registry for NativeRegistry {
    fn keys(&self, key: RegistryKey<'_>) -> Result<Vec<String>, RegistryFailure> {
        let key = Open::key(key, KEY_QUERY_VALUE | KEY_ENUMERATE_SUB_KEYS, false)?;
        // SAFETY: the key is open, and `length` is that of the buffer.
        key.names(|key, at, name, length| unsafe {
            RegEnumKeyExW(
                key,
                at,
                name,
                length,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        })
    }

    fn values(&self, key: RegistryKey<'_>) -> Result<Vec<String>, RegistryFailure> {
        let key = Open::key(key, KEY_QUERY_VALUE, false)?;
        // SAFETY: the key is open, and `length` is that of the buffer.
        key.names(|key, at, name, length| unsafe {
            RegEnumValueW(
                key,
                at,
                name,
                length,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        })
    }

    fn value(&self, key: RegistryKey<'_>, name: &str) -> Result<(u32, Vec<u8>), RegistryFailure> {
        let key = Open::key(key, KEY_QUERY_VALUE, false)?;
        let name = wide(name);
        let mut data = vec![0; 512];
        loop {
            let mut kind = 0;
            let mut length = size(data.len());
            // SAFETY: the key is open, `name` ends in zero, and `length` is that
            // of `data`.
            let status = unsafe {
                RegQueryValueExW(
                    key.0,
                    name.as_ptr(),
                    null(),
                    &raw mut kind,
                    data.as_mut_ptr(),
                    &raw mut length,
                )
            };
            if status == ERROR_MORE_DATA {
                data.resize(data.len() * 2, 0);
                continue;
            }
            operation(status)?;
            data.truncate(length as usize);
            return Ok((kind, data));
        }
    }

    fn create(&self, key: RegistryKey<'_>) -> Result<(), RegistryFailure> {
        Open::key(key, KEY_ALL_ACCESS, true).map(drop)
    }

    fn set_value(
        &self,
        key: RegistryKey<'_>,
        name: &str,
        kind: u32,
        data: &[u8],
    ) -> Result<(), RegistryFailure> {
        let key = Open::key(key, KEY_ALL_ACCESS, true)?;
        let name = wide(name);
        // SAFETY: the key is open, `name` ends in zero, and `data` is as long as
        // the call says.
        operation(unsafe {
            RegSetValueExW(
                key.0,
                name.as_ptr(),
                0,
                kind,
                data.as_ptr(),
                size(data.len()),
            )
        })
    }

    fn delete_value(&self, key: RegistryKey<'_>, name: &str) -> Result<(), RegistryFailure> {
        let key = Open::key(key, KEY_SET_VALUE, false)?;
        // SAFETY: the key is open, and the name ends in zero.
        operation(unsafe { RegDeleteValueW(key.0, wide(name).as_ptr()) })
    }

    fn delete_key(&self, parent: RegistryKey<'_>, name: &str) -> Result<(), RegistryFailure> {
        let access = KEY_ENUMERATE_SUB_KEYS | KEY_QUERY_VALUE | KEY_SET_VALUE | DELETE;
        let parent = Open::key(parent, access, false)?;
        // Without a name the call would empty `parent`.
        if name.is_empty() {
            return operation(ERROR_BADKEY);
        }
        // SAFETY: the key is open, and the name ends in zero.
        operation(unsafe { RegDeleteTreeW(parent.0, wide(name).as_ptr()) })
    }

    fn broadcast(&self, name: &str, milliseconds: u32) -> (i64, i64) {
        let text = wide(name);
        let mut sent = 0;
        // SAFETY: the name is absent or a zero-terminated string that outlives
        // the call, and `sent` is where the result goes.
        let result = unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                if name.is_empty() {
                    0
                } else {
                    text.as_ptr() as isize
                },
                SMTO_ABORTIFHUNG,
                milliseconds,
                &raw mut sent,
            )
        };
        (result as i64, sent.cast_signed() as i64)
    }
}

/// An open key.
struct Open(HKEY);

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: nothing else holds the key. Closing a predefined one has no
        // effect.
        unsafe { RegCloseKey(self.0) };
    }
}

impl Open {
    /// Opens `key` with the rights `access`, or makes it where `create` says so.
    fn key(key: RegistryKey<'_>, access: u32, create: bool) -> Result<Self, RegistryFailure> {
        Self::reach(key, access, create).map_err(|status| RegistryFailure::Open(described(status)))
    }

    fn reach(key: RegistryKey<'_>, access: u32, create: bool) -> Result<Self, u32> {
        let root = Self::root(key)?;
        // The performance data has no keys, and only its predefined one opens it.
        if key.root == RegistryRoot::PerformanceData && !create {
            return Ok(root);
        }
        let access = access
            | match key.view {
                RegistryView::Own => 0,
                RegistryView::Bits32 => KEY_WOW64_32KEY,
                RegistryView::Bits64 => KEY_WOW64_64KEY,
            };
        let path = wide(key.path);
        let mut handle = null_mut();
        // SAFETY: `root` is open, `path` ends in zero, and `handle` is where the
        // key goes.
        let status = unsafe {
            if create {
                RegCreateKeyExW(
                    root.0,
                    path.as_ptr(),
                    0,
                    null(),
                    REG_OPTION_NON_VOLATILE,
                    access,
                    null(),
                    &raw mut handle,
                    null_mut(),
                )
            } else {
                RegOpenKeyExW(root.0, path.as_ptr(), 0, access, &raw mut handle)
            }
        };
        if status == 0 {
            Ok(Self(handle))
        } else {
            Err(status)
        }
    }

    fn root(key: RegistryKey<'_>) -> Result<Self, u32> {
        let mut root = match key.root {
            RegistryRoot::LocalMachine => HKEY_LOCAL_MACHINE,
            RegistryRoot::Users => HKEY_USERS,
            RegistryRoot::ClassesRoot => HKEY_CLASSES_ROOT,
            RegistryRoot::CurrentUser => HKEY_CURRENT_USER,
            RegistryRoot::CurrentConfig => HKEY_CURRENT_CONFIG,
            RegistryRoot::PerformanceData => HKEY_PERFORMANCE_DATA,
            RegistryRoot::DynData => HKEY_DYN_DATA,
        };
        if let Some(computer) = key.computer {
            let computer = wide(computer);
            // SAFETY: `computer` ends in zero, and `root` is where the key goes.
            let status = unsafe { RegConnectRegistryW(computer.as_ptr(), root, &raw mut root) };
            if status != 0 {
                return Err(status);
            }
        }
        Ok(Self(root))
    }

    /// The names that `next` gives for this key by number: it puts one into a
    /// buffer and its length where that of the buffer was.
    fn names(
        &self,
        next: impl Fn(HKEY, u32, *mut u16, *mut u32) -> u32,
    ) -> Result<Vec<String>, RegistryFailure> {
        let mut names = Vec::new();
        let mut buffer = vec![0; LONGEST_NAME];
        for at in 0.. {
            let mut length = size(buffer.len());
            match next(self.0, at, buffer.as_mut_ptr(), &raw mut length) {
                0 => names.push(String::from_utf16_lossy(&buffer[..length as usize])),
                ERROR_NO_MORE_ITEMS => break,
                status => return Err(RegistryFailure::Operation(described(status))),
            }
        }
        Ok(names)
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn size(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

fn operation(status: u32) -> Result<(), RegistryFailure> {
    if status == 0 {
        Ok(())
    } else {
        Err(RegistryFailure::Operation(described(status)))
    }
}

fn described(code: u32) -> RegistryError {
    let number = code.cast_signed();
    let text = std::io::Error::from_raw_os_error(number).to_string();
    RegistryError {
        code,
        message: text
            .strip_suffix(&format!(" (os error {number})"))
            .unwrap_or(&text)
            .to_owned(),
    }
}
