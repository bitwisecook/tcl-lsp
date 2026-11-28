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

//! Work package P04 of item 264a: `tcl-compiler`'s registry-reading unit tests
//! from these `src` modules, moved here or rewritten against the public API
//! (`docs/work/name-handling/ownership/registry-test-moves-compiler.tsv`).
//! One file per source module; shared builders are in `crate::unit_support`.
//!
//! - `analyser/authenticated_report`
//! - `analyser/bounds_checks`
//! - `analyser/class_hierarchy`
//! - `analyser/class_lattice`
//! - `analyser/commands`
//! - `analyser/diagnostic_subject`
//! - `analyser/dispatch`
//! - `analyser/indirection`
//! - `analyser/input`
//! - `analyser/interp_visibility`
//! - `analyser/irules_event_checks`
//! - `analyser/item_tree`
//! - `analyser/logical_variable_alpha`
//! - `analyser/name_producer_tests`
//! - `analyser/original_definer`
//! - `analyser/original_members`
//! - `analyser/per_item`
//! - `analyser/provider_definition`
//! - `analyser/recovery`
//! - `analyser/scope`
//! - `analyser/snapshot`
//! - `analyser/source_integrity`
//! - `analyser/syntax_checks`
//! - `analyser/tk_checks`
//! - `analyser/types`
//! - `analyser/utils`
//! - `analyser/variable_alias_templates`
//! - `analyser/variable_source_declarations`
