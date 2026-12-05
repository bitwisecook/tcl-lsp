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

//! Compilation units and the whole-unit passes that consume them.
//!
//! [`compilation_unit`] drives lowering, binding and the value fixpoint.
//! [`source_graph`] and [`ssa_source_view`] query the retained source in a
//! built unit. Per-function analysis lives in `tcl-analysis`.

// Retained source and runtime receipts require deeper auto-trait evaluation.
#![recursion_limit = "256"]
#![deny(missing_docs)]

// Host diagnostics cannot observe the private transcript worker.
macro_rules! eprintln {
    ($($arg:tt)*) => {
        if ::tcl_runtime_api::diagnostic_output::host_diagnostics_enabled() {
            ::std::eprintln!($($arg)*);
        }
    };
}

/// Entry points and records for building and consuming compilation units.
pub mod api {
    pub use crate::compilation_unit::{CompilationUnit, FunctionUnit, UnitBuildOptions};
}

pub mod body_analysis_capsule;
pub mod compilation_unit;
pub mod connection_scope;

#[cfg(test)]
mod depth_guard;
pub mod durable_inventory;
pub mod gvn;
pub mod inline_uplevel;
pub mod interprocedural;
pub mod irules_checks;
pub(crate) mod lattice_rebase;
pub mod method_barrier;
pub mod object_types;
pub mod path_concat;
pub mod rendered_properties;
pub mod report_correspondence;
pub mod shimmer;
pub mod source_graph;
pub mod source_reads;
pub mod ssa_source_view;
pub mod taint;
pub mod taint_interproc;
pub mod unit_scope;
pub mod uri_split;
pub mod value_provenance;
pub mod value_queries;
pub mod var_escape;

/// Crate version string.
///
/// ```
/// assert!(!tcl_unit::VERSION.is_empty());
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod source_word_tests;
