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

//! The loop declarations of `foreach`, `lmap`, `for` and `while` over the
//! registry's iteration protocol.

use tcl_registry::value_transfer::iteration::IterationSemantics;

/// `foreach varList list ?varList list …? body`.
pub static FOREACH: IterationSemantics = IterationSemantics::over_lists(false);

/// `lmap varList list ?varList list …? body`.
pub static LMAP: IterationSemantics = IterationSemantics::over_lists(true);

/// `for start test next body`.
pub static FOR: IterationSemantics = IterationSemantics::counted();

/// `while test body`.
pub static WHILE: IterationSemantics = IterationSemantics::conditional();
