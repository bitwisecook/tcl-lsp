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

//! Work package P13 of item 264a: `tcl-compiler`'s registry-reading unit tests
//! from these `src` modules, moved here or rewritten against the public API
//! (`docs/work/name-handling/ownership/registry-test-moves-compiler.tsv`).
//! One file per source module; shared builders are in `crate::unit_support`.
//!
//! - `alias`
//! - `cfg`
//! - `compiler_checks`
//! - `dataflow_graph`
//! - `declared_frame_effects`
//! - `def_use`
//! - `dynamic_names`
//! - `executable_ir`
//! - `expression_rewrite`
//! - `inline_uplevel`
//! - `interval_bounds`
//! - `intervals`
//! - `loops`
//! - `native_compilation_admission`
//! - `native_lowering`
//! - `path_concat`
//! - `regex_source`
//! - `source_command_observation`
//! - `specialise_factories`
//! - `subst_nocommands`
//! - `uri_split`
//! - `value_shapes`
//! - `var_refs`
//! - `var_scoping`

mod alias;
mod cfg;
mod compiler_checks;
mod compiler_checks_list_element_shimmer_controls;
mod compiler_checks_payload_contract_tests;
mod compiler_checks_retained_taint_sink_source_tests;
mod dataflow_graph;
mod declared_frame_effects;
mod def_use;
mod dynamic_names;
mod executable_ir;
mod expression_rewrite;
mod inline_uplevel;
mod interval_bounds;
mod intervals;
mod loops;
mod native_compilation_admission;
mod native_lowering;
mod native_lowering_cells;
mod native_lowering_lower_evaluated_region_tests;
mod path_concat;
mod regex_source;
mod source_command_observation;
mod specialise_factories;
mod subst_nocommands;
mod uri_split;
mod uri_split_registry_label_geometry_tests;
mod value_shapes;
mod var_refs;
mod var_scoping;
