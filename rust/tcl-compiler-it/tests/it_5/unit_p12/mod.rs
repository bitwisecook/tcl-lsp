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

//! Work package P12 of item 264a: `tcl-compiler`'s registry-reading unit tests
//! from these `src` modules, moved here or rewritten against the public API
//! (`docs/work/name-handling/ownership/registry-test-moves-compiler.tsv`).
//! One file per source module; shared builders are in `crate::unit_support`.
//!
//! - `place_bridge`
//! - `provider_fixtures`
//! - `raw_binding`
//! - `realm`
//! - `rendered_properties`
//! - `script_arg`
//! - `script_binds`
//! - `semantic_analysis`
//! - `side_effects`
//! - `signature_scan`
//! - `slot_allocation`
//! - `source_graph`
//! - `static_loops`
//! - `table_value_provenance`
//! - `tcl_expr_eval`
//! - `type_infer`
//! - `unit_scope`
//! - `value_provenance`
//! - `value_transfer`
//! - `var_observability`
//! - `var_resolve`
//! - `variable_bindings`
//! - `word_subst`
//! - `world_state_ssa`

mod place_bridge;
mod provider_fixtures;
mod raw_binding;
mod realm;
mod rendered_properties;
mod script_arg;
mod script_binds;
mod semantic_analysis;
mod side_effects;
mod signature_scan;
mod slot_allocation;
mod source_graph;
mod static_loops;
mod tcl_expr_eval;
mod type_infer;
mod unit_scope;
mod value_provenance;
mod value_transfer;
mod var_observability;
mod var_resolve;
mod variable_bindings;
mod word_subst;
mod world_state_ssa;
