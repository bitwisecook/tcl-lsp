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

//! `tcl-compiler` integration tests assigned to CI shard 3, one module per
//! former test binary, linked once instead of 13 times
//! (`scripts/dev/rust-test-binary-shards.tsv`). Add a test file here as a
//! module; a new top-level `tests/*.rs` is a binary of its own.

#[path = "../../../tcl-compiler/tests/support/body_identity.rs"]
mod body_identity;
#[path = "../../../tcl-compiler/tests/support/function_identity.rs"]
mod function_identity;

mod command_segmenter;
mod complexity_guard;
mod fp_depth;
mod lsp_shimmer_conditional_source;
mod optimiser;
mod optimiser_depth;
mod side_effects_binding;
mod signature_scan;
mod taint;
mod tcl_expr_eval;
mod type_propagation;
mod var_escape_residual2;
mod w210_short_circuit;

#[path = "../unit_support/mod.rs"]
mod unit_support;

// Item 264a work packages: tcl-compiler unit tests moved out of `src`.
mod unit_p02;
mod unit_p06;
mod unit_p10;

/// Installs the shipped command surfaces; every test calls it before its
/// first registry read.
fn install_surfaces() {
    tcl_registry::install_shipped().expect("the shipped surface set installs");
}
