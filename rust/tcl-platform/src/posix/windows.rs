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
//! The errno Tcl gives each Windows error (`Tcl_WinConvertError`).

/// The errno of the system or socket error `code`, `EINVAL` for one that has
/// none of its own.
pub(super) fn errno(code: i32) -> &'static str {
    match code {
        2 | 3 | 15 | 18 | 53 | 63 | 64 | 67 | 110 | 123 | 161 => "ENOENT",
        4 | 113 => "EMFILE",
        5 | 12 | 16 | 32 | 33 | 65 | 158 | 167 => "EACCES",
        6 | 114 | 130 => "EBADF",
        7..=9 | 14 => "ENOMEM",
        10 => "E2BIG",
        11 => "ENOEXEC",
        17 | 107 => "EXDEV",
        19 => "EROFS",
        20 | 27 | 34 => "ENXIO",
        21 | 28 | 51 | 54 => "EBUSY",
        22..=26 | 29..=31 | 57..=59 | 69 | 83 | 88 => "EIO",
        35 | 36 | 68 | 84 => "ENFILE",
        39 | 62 | 82 | 112 => "ENOSPC",
        50 | 55 | 66 => "ENODEV",
        52 | 80 | 85 | 145 | 183 => "EEXIST",
        56 | 70 | 72 | 89 | 108 | 142 | 231 => "EAGAIN",
        61 => "EFBIG",
        86 => "EPERM",
        109 | 230 | 232 | 233 => "EPIPE",
        115 => "EFAULT",
        128 | 129 | 184 => "ECHILD",
        132 => "ESPIPE",
        206 => "ENAMETOOLONG",
        267 => "ENOTDIR",
        _ => usize::try_from(code - FIRST_SOCKET_ERROR)
            .ok()
            .and_then(|at| SOCKET_ERRORS.get(at))
            .copied()
            .unwrap_or("EINVAL"),
    }
}

/// `WSAEWOULDBLOCK`, the first of the numbers [`SOCKET_ERRORS`] names in order.
const FIRST_SOCKET_ERROR: i32 = 10035;

const SOCKET_ERRORS: &[&str] = &[
    "EAGAIN",
    "EINPROGRESS",
    "EALREADY",
    "ENOTSOCK",
    "EDESTADDRREQ",
    "EMSGSIZE",
    "EPROTOTYPE",
    "ENOPROTOOPT",
    "EPROTONOSUPPORT",
    "ESOCKTNOSUPPORT",
    "EOPNOTSUPP",
    "EPFNOSUPPORT",
    "EAFNOSUPPORT",
    "EADDRINUSE",
    "EADDRNOTAVAIL",
    "ENETDOWN",
    "ENETUNREACH",
    "ENETRESET",
    "ECONNABORTED",
    "ECONNRESET",
    "ENOBUFS",
    "EISCONN",
    "ENOTCONN",
    "ESHUTDOWN",
    "ETOOMANYREFS",
    "ETIMEDOUT",
    "ECONNREFUSED",
    "ELOOP",
    "ENAMETOOLONG",
    "EHOSTDOWN",
    "EHOSTUNREACH",
    "ENOTEMPTY",
    "EAGAIN",
    "EUSERS",
    "EDQUOT",
    "ESTALE",
    "EREMOTE",
];
