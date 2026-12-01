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

//! `tcl-codegen` integration tests assigned to CI shard 5, one module per
//! former test binary, linked once instead of 5 times
//! (`scripts/dev/rust-test-binary-shards.tsv`). Add a test file here as a
//! module; a new top-level `tests/*.rs` is a binary of its own.

#[path = "../../../tcl-compiler/tests/support/body_identity.rs"]
mod body_identity;
#[path = "../it_3/test_support.rs"]
#[allow(dead_code)]
mod test_support;

mod differential_codegen;
mod inliner_containment;
mod inlining_rename;
mod real_job_fixtures;
mod wasm_backend_units;
mod wasm_codegen;
mod wasm_execute;
mod wasm_native_add_units;
mod wasm_pipeline_units;

/// Installs the shipped command surfaces; every test calls it before its
/// first registry read.
fn install_surfaces() {
    tcl_registry::install_shipped().expect("the shipped surface set installs");
}
