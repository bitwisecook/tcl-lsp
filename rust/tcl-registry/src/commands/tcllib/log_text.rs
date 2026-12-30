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

//! The commands of the tcllib packages `log` and `logger` that write their
//! text to a log and do nothing else with it. `log::logsubst` is not one,
//! because it substitutes the text.

/// Without the leading `::`. `logger::initNamespace` makes the commands named
/// after a level in the caller's namespace.
pub(crate) const TEXT_COMMANDS: &[&str] = &[
    "log::log",
    "log::logMsg",
    "log::logError",
    "log::debug",
    "log::info",
    "log::notice",
    "log::warning",
    "log::warn",
    "log::error",
    "log::critical",
    "log::alert",
    "log::emergency",
];
