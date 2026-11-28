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

//! Work package P02 of item 264a: `tcl-compiler`'s registry-reading unit tests
//! from these `src` modules, moved here or rewritten against the public API
//! (`docs/work/name-handling/ownership/registry-test-moves-compiler.tsv`).
//! One file per source module; shared builders are in `crate::unit_support`.
//!
//! - `analyser/diagnostics`
//! - `analyser/diagnostics/dataflow`
//! - `analyser/diagnostics/fp`
//! - `analyser/diagnostics/helpers`
//! - `analyser/diagnostics/original_control_advice`
//! - `analyser/diagnostics/original_positioned_callee`
//! - `analyser/diagnostics/original_roles`
//! - `analyser/diagnostics/proven`
//! - `analyser/diagnostics/security`
//! - `analyser/diagnostics/unresolved`
//! - `analyser/diagnostics/usage`
//! - `analyser/diagnostics/validity`
//! - `analyser/diagnostics/var_command`
//! - `analyser/diagnostics/version_gate`
//! - `analyser/diagnostics/widget_command`

mod diagnostics;
