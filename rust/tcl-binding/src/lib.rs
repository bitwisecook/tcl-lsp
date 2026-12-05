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

//! Command and variable binding over the structured IR.
//!
//! - [`command_binding`] — the binding walk, its realms and reports, and
//!   binding's facts in the `tcl-ir` slots ([`command_binding::ir`],
//!   [`command_binding::cfg`]).
//! - [`registry_invocation`] — the registry invocation adapter and the
//!   source-structure queries over a finished report.
//! - [`signature_scan`] — the signature records binding issues.
//! - [`var_resolve`], [`variable_bindings`], [`dynamic_names`] — variable
//!   resolution and its proofs.
//! - [`ir_helpers`] — recursive IR and expression helpers.

// Retained source and runtime receipts require deeper auto-trait evaluation.
#![recursion_limit = "256"]

// Host diagnostics cannot observe the private transcript worker.
macro_rules! eprintln {
    ($($arg:tt)*) => {
        if ::tcl_runtime_api::diagnostic_output::host_diagnostics_enabled() {
            ::std::eprintln!($($arg)*);
        }
    };
}

pub mod allocated_instance;
pub mod array_destruction;
pub mod captured_cell;
pub mod command_binding;
mod contents_source;
pub mod declarations;
pub mod declared_frame_effects;
pub mod dictionary_bindings;
pub mod dynamic_names;
pub mod execution_region;
pub mod existence_query;
pub mod ir_helpers;
pub mod lambda_literal;
pub mod literal_contents;
pub mod math_function_binding;
pub mod native;
pub mod native_compilation_admission;
pub mod native_numeric;
pub mod place_bridge;
pub mod project_paths;
pub mod raw_binding;
pub mod realm;
pub mod registry_invocation;
pub mod script_binds;
pub mod signature_scan;
pub mod site_claims;
pub mod stubs;
pub mod var_refs;
pub mod var_resolve;
pub mod var_scoping;
pub mod variable_bindings;
pub mod word_subst;

#[cfg(test)]
mod test_oo_grammar;
