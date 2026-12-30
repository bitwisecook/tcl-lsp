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
//! What Windows keeps of a file or directory beyond what the standard library
//! reads.

use std::io;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FindClose, FindFirstFileW, GetVolumeInformationW, SetFileAttributesW, WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The text in `units` up to its zero.
fn text(units: &[u16]) -> String {
    let end = units.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&units[..end.unwrap_or(units.len())])
}

/// # Errors
/// Windows' own.
pub fn set_attributes(path: &str, bits: u32) -> io::Result<()> {
    // SAFETY: the name ends in zero.
    if unsafe { SetFileAttributesW(wide(path).as_ptr(), bits) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The 8.3 name of the last element of `path`, where it has one of its own.
#[must_use]
pub fn short_name(path: &str) -> Option<String> {
    let mut found = WIN32_FIND_DATAW::default();
    // SAFETY: the name ends in zero, and `found` is where the entry goes.
    let search = unsafe { FindFirstFileW(wide(path).as_ptr(), &raw mut found) };
    if search == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: the search is open and nothing else holds it.
    unsafe { FindClose(search) };
    Some(text(&found.cAlternateFileName)).filter(|name| !name.is_empty())
}

/// The kind of filesystem of the volume at the start of the absolute `path`.
#[must_use]
pub fn volume_kind(path: &str) -> Option<String> {
    let root = path.find('/').map_or(path, |at| &path[..=at]);
    let mut kind = [0; 32];
    // SAFETY: the name ends in zero, and `kind` is as long as the call says.
    let found = unsafe {
        GetVolumeInformationW(
            wide(root).as_ptr(),
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            kind.as_mut_ptr(),
            32,
        )
    };
    (found != 0).then(|| text(&kind))
}

/// Whether the user of this process owns `path`.
#[must_use]
pub fn is_owned(path: &str) -> bool {
    let mut owner = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: the name ends in zero, and the results have a place each.
    let status = unsafe {
        GetNamedSecurityInfoW(
            wide(path).as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &raw mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &raw mut descriptor,
        )
    };
    if status != ERROR_SUCCESS {
        return false;
    }
    let is_own = user_token().is_some_and(|token| {
        // SAFETY: the call that filled `token` put a `TOKEN_USER` at its start,
        // whose identifier points into `token`; `owner` is valid until
        // `descriptor` is freed.
        unsafe { EqualSid(owner, (*token.as_ptr().cast::<TOKEN_USER>()).User.Sid) != 0 }
    });
    // SAFETY: the system allocated the descriptor for this call.
    unsafe { LocalFree(descriptor) };
    is_own
}

/// The `TOKEN_USER` of this process, in a buffer aligned for it.
fn user_token() -> Option<Vec<usize>> {
    let mut token = null_mut();
    // SAFETY: `token` is where the handle goes.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return None;
    }
    let mut size = 0;
    // SAFETY: the token is open; the first call only asks for the size, and the
    // second gets a buffer of that size.
    unsafe {
        GetTokenInformation(token, TokenUser, null_mut(), 0, &raw mut size);
        let mut buffer = vec![0_usize; (size as usize).div_ceil(size_of::<usize>())];
        let done = GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size,
            &raw mut size,
        );
        CloseHandle(token);
        (done != 0 && size != 0).then_some(buffer)
    }
}
