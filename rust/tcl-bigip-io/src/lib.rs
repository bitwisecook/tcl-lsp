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

//! Compatibility imports for the shared BIG-IP archive reader.

#![forbid(unsafe_code)]

pub use bigip_archive::*;

pub mod paths;
pub use paths::{
    DEFAULT_PASSPHRASE_ENV, LoadedConfig, PassphraseOptions, PathError, load_paths, read_path,
    resolve_passphrase,
};

/// UCS reader and the CLI's convention for supplying a passphrase.
pub mod ucs {
    pub use bigip_archive::ucs::*;
    pub use bigip_archive_input::DEFAULT_PASSPHRASE_ENV;
}
