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

//! IR, CFG, SSA, and codegen for the Tcl compiler pipeline.
//!
//! Exported modules:
//!
//! - [`expr_ast`] — structured AST for `[expr]` expressions, including
//!   operator enums, expression nodes, and rendering.
//! - [`command_binding::ir`] — the `tcl-ir` intermediate representation
//!   with binding's facts in its slots: [`Statement`](command_binding::ir::Statement),
//!   [`Script`](command_binding::ir::Script), [`Module`](command_binding::ir::Module)
//!   and supporting types.
//! - [`expr_parser`] — Pratt parser that converts expression tokens
//!   into [`ExprNode`] trees.
//! - [`naming`] — variable and command name normalisation utilities.
//! - [`command_binding::cfg`] — the `tcl-ir` control-flow graph with
//!   binding's facts in its slots.
//! - Lowering, CFG construction and SSA live in the `tcl-lowering` crate,
//!   below this one; [`ssa_source_view`] holds the SSA queries that read a
//!   built unit.
//! - The bytecode/WASM emitters, inlining and the compile service live in
//!   the `tcl-codegen` crate, which depends on this one.
//! - [`types`] — Tcl intrep type lattice:
//!   [`TclType`](types::TclType), [`TypeLattice`](types::TypeLattice),
//!   [`type_join`](types::type_join).
//! - [`ir_helpers`] — recursive IR/expression helpers:
//!   [`defs_from_ir_script`](ir_helpers::defs_from_ir_script),
//!   [`defs_from_expr`](ir_helpers::defs_from_expr) for extracting
//!   variable definitions from structured IR trees and expression
//!   command substitutions.
//! - [`var_refs`] — variable-reference scanning:
//!   [`VarReferenceScanner`](var_refs::VarReferenceScanner) for
//!   extracting variable reads from Tcl words/scripts, with LRU
//!   caching.
//! - [`parsing`] — the parsing frontend.  Houses the canonical
//!   red-green concrete syntax tree under
//!   [`parsing::syntax`]; the position-independent
//!   green layer ([`parsing::syntax::green`])
//!   is the lossless representation of the source text.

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

pub mod analyser;
pub mod auto_path_eval;
pub mod backend_registry;
pub mod body_analysis_capsule;
pub mod codegen_helpers;
pub mod common_aot_plan;
pub mod compilation_unit;
#[doc(hidden)]
pub mod compile_84;
pub mod compiler_checks;
mod condition_facts;
pub mod connection_scope;
pub mod dataflow_graph;
pub mod dead_stores;
#[doc(hidden)]
#[cfg(test)]
mod test_oo_grammar;

#[cfg(test)]
mod depth_guard;
pub mod dispatch_proof;
pub mod durable_inventory;
pub mod executable_ir;
pub mod expression_rewrite;
// The `expr` AST and Pratt parser live in the shared `tcl-syntax` crate,
// consumed by both the compiler and the runtime port. Re-exported here so
// `crate::expr_ast` / `crate::expr_parser` resolve for in-crate consumers and
// the LSP bindings.
pub use tcl_expr::ast as expr_ast;
pub use tcl_expr::expr::parser as expr_parser;
pub mod gvn;
mod increment_rewrite;
pub mod inline_uplevel;
pub mod interprocedural;
pub mod interval_bounds;
pub mod intervals;
pub mod irules_checks;
pub mod issued;
#[doc(hidden)]
pub mod lattice_rebase;
pub mod mixed_region_plan;
#[doc(hidden)]
pub mod native_integer_proof;
pub mod native_lowering;
pub mod object_types;
// Name normalisation lives in the shared `tcl-syntax` crate; re-exported so
// `crate::naming::*` resolves across the compiler.
pub use tcl_syntax::naming;
pub mod optimiser;
pub mod path_concat;
pub(crate) mod read_schedule;
pub mod regex_source;
pub mod rendered_properties;
pub mod representation_plan;
pub mod scan_predicate;
pub mod sccp;
pub mod script_arg;
pub mod semantic_analysis;
pub mod semantic_optimisation;
pub mod shimmer;
pub mod side_effects;
pub mod source_command_observation;
pub mod source_graph;
pub mod ssa_source_view;
pub mod static_loops;
mod table_value_provenance;
pub mod taint;
pub mod taint_interproc;
pub mod target_contract;
pub mod type_infer;
pub mod types;
pub mod unit_scope;
pub mod uri_split;
pub mod value_provenance;
pub mod value_shapes;
pub mod value_transfer;
pub mod var_escape;
pub mod world_state_ssa;

// Re-export key types for convenience.
pub use expr_ast::ExprNode;
pub use expr_parser::{parse_expr, parse_expr_for_profile};
pub use tcl_expr::{BinOp, ExprOffset, UnaryOp};

/// Crate version string.
///
/// ```
/// assert!(!tcl_compiler::VERSION.is_empty());
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod source_word_tests;
