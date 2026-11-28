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

//! Work package P11 of item 264a: `tcl-compiler`'s registry-reading unit tests
//! from these `src` modules, moved here or rewritten against the public API
//! (`docs/work/name-handling/ownership/registry-test-moves-compiler.tsv`).
//! One file per source module; shared builders are in `crate::unit_support`.
//!
//! - `allocated_instance`
//! - `analysis_control`
//! - `array_destruction`
//! - `auto_path_eval`
//! - `backend_registry`
//! - `body_analysis_capsule`
//! - `captured_cell`
//! - `cell_state_ssa`
//! - `common_aot_plan`
//! - `compilation_unit`
//! - `connection_scope`
//! - `const_subst`
//! - `contents_source`
//! - `deferred_writes`
//! - `depth_guard`
//! - `dictionary_bindings`
//! - `dispatch_proof`
//! - `environment_ingress`
//! - `execution_region`
//! - `existence_query`
//! - `gvn`
//! - `increment_rewrite`
//! - `ir`
//! - `ir_helpers`
//! - `lambda_literal`
//! - `lattice_rebase`
//! - `literal_contents`
//! - `lowering_hooks`
//! - `math_function_binding`
//! - `memory_ssa`
//! - `mixed_region_plan`
//! - `native_byte_compilation`
//! - `native_integer_proof`
//! - `native_numeric`
//! - `object_types`
