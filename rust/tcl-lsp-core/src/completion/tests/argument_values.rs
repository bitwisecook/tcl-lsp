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

//! Argument-position candidates: subcommands, switches, event names and enumerated values.

// subcommand completion
//
// When the cursor sits at word-index 1 of a known command
// whose spec declares non-empty `subcommands`, the
// completion surface lists subcommand names (not user procs
// or unrelated built-ins).

// switch completion
//
// When the partial starts with `-` and the surrounding
// command's spec declares matching options, the completion
// surface lists option names (not subcommands or built-ins).

// -- subcommand argument-value completion ----

// Dialect-profile availability (dialect-profile-model.md): the §5.1
// available_subcommands gap and the §5.2 option semantics in
// completion.
