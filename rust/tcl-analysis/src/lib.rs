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

//! The per-function value passes and executable IR: everything a function
//! unit's record is computed from that does not read a built unit.
//!
//! - [`sccp`] is the sparse conditional constant lattice, over the shared
//!   value transfer in [`value_transfer`]; [`procedure_summaries`] is what a
//!   run reads of its module's procedures.
//! - [`type_infer`], [`intervals`] and [`interval_bounds`], [`static_loops`],
//!   [`side_effects`], [`value_shapes`], [`dataflow_graph`],
//!   [`condition_facts`], [`expression_rewrite`], [`literal_numbers`], [`scan_predicate`],
//!   [`scope_aliases`] and [`trace_facts`] are the per-function passes and
//!   the facts they share.
//! - [`executable_ir`], [`world_state_ssa`], [`dispatch_proof`] and
//!   [`semantic_analysis`] build the target-neutral executable semantics a
//!   function unit carries.

#![recursion_limit = "256"]
#![deny(missing_docs)]

// Host diagnostics cannot observe the private transcript worker.
#[cfg(debug_assertions)]
macro_rules! eprintln {
    ($($arg:tt)*) => {
        if ::tcl_runtime_api::diagnostic_output::host_diagnostics_enabled() {
            ::std::eprintln!($($arg)*);
        }
    };
}

pub mod condition_facts;
pub mod dataflow_graph;
pub mod dispatch_proof;
pub mod emission;
pub mod escape_facts;
pub mod executable_ir;
pub mod expression_rewrite;
pub mod interval_bounds;
pub mod intervals;
pub mod literal_numbers;
pub mod native;
pub mod procedure_summaries;
pub mod scan_predicate;
pub mod sccp;
pub mod scope_aliases;
pub mod semantic_analysis;
pub mod side_effects;
pub mod static_loops;
pub mod trace_facts;
pub mod type_infer;
pub mod value_shapes;
pub mod value_transfer;
pub mod world_state_ssa;
