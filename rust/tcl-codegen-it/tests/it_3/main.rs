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

//! `tcl-codegen` integration tests assigned to CI shard 3, one module per
//! former test binary, linked once instead of 6 times
//! (`scripts/dev/rust-test-binary-shards.tsv`). Add a test file here as a
//! module; a new top-level `tests/*.rs` is a binary of its own.

#[path = "../../../tcl-compiler/tests/support/body_identity.rs"]
mod body_identity;
#[path = "../../../tcl-compiler/tests/support/function_identity.rs"]
mod function_identity;
#[path = "../../../tcl-codegen/tests/support/vm_compiled.rs"]
#[allow(dead_code)]
mod vm_compiled;

mod body_command_dis_oracle;
mod cfg_builder;
mod codegen_cmd_subst;
mod codegen_control_flow;
mod codegen_expressions;
mod codegen_peephole;
mod codegen_statements;
mod codegen_structured;
mod codegen_values;
mod compile_service;
#[allow(dead_code)]
mod compiled;
mod emitter_byte_top_namespace;
mod emitter_bytecoded;
mod emitter_generate;
mod emitter_loop_blocks;
mod emitter_terminator;
mod emitter_top_namespace;
mod emitter_try_blocks;
mod emitter_units;
mod inlining;
mod inlining_interproc_residual;
mod inlining_units;
mod native_control_carrier;
mod optimiser_codegen_residual;
mod ordered_locals;
mod release_optimiser_safety;
mod release_units;
mod runtime_entry;
mod site_claims;
mod smoke;
#[allow(dead_code)]
mod test_support;
mod u_codegen_ctx;
mod u_hook_operands;
mod u_native_authored_bracket;
mod u_native_compiler_pass;
mod u_native_concat;
mod u_native_coroutine;
mod u_native_each;
mod u_native_error;
mod u_native_failure;
mod u_native_format;
mod u_native_introspection;
mod u_native_list_index;
mod u_native_mathop;
mod u_native_namespace_string;
mod u_native_namespace_upvar;
mod u_native_regexp;
mod u_native_switch;
mod u_native_unset;
mod u_native_variable_preparation;
mod u_operand_width;
mod u_splice_emission;

/// Installs the shipped command surfaces; every test calls it before its
/// first registry read.
fn install_surfaces() {
    tcl_registry::install_shipped().expect("the shipped surface set installs");
}
