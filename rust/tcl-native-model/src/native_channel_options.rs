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

//! The typed channel operations of the generic `fconfigure` options.

use tcl_cmd_core::channel::ConfigOption;

/// The typed channel operation both runtimes run for a generic `fconfigure`
/// option name; channel-driver options have none.
#[must_use]
pub fn fconfigure_runtime_option(name: &str) -> Option<ConfigOption> {
    match name {
        "-blocking" => Some(ConfigOption::Blocking),
        "-buffering" => Some(ConfigOption::Buffering),
        "-buffersize" => Some(ConfigOption::BufferSize),
        "-encoding" => Some(ConfigOption::Encoding),
        "-eofchar" => Some(ConfigOption::EofChar),
        "-profile" => Some(ConfigOption::Profile),
        "-translation" => Some(ConfigOption::Translation),
        _ => None,
    }
}
