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

//! `tcl-vm-it` integration tests assigned to CI shard 4, one module per
//! former test binary, linked once
//! (`scripts/dev/rust-test-binary-shards.tsv`). Add a test file here as a
//! module; a new top-level `tests/*.rs` is a binary of its own.

mod capability;
mod channel_binary_read_e2e;
mod clock_library_e2e;
mod cmd_thread_e2e;
#[path = "../common/mod.rs"]
mod common;
mod compiled_cache_list_length;
mod cross_version_command_surface_e2e;
mod cross_version_vars_e2e;
mod formal_slot_identity;
mod language_e2e;
mod name_lookup_issue_witnesses;
mod native_mathfunc_bootstrap;
mod nested_compile_time;
mod oo_object_naming_e2e;
mod package_diagnostics_e2e;
mod regexp_capture_iteration;
mod regexp_hex_escapes;
mod regexp_start_anchor_witnesses;
mod selected_frame_coroutines;
mod string_is_failindex_receipt;
mod tcltest_load;

/// Installs the shipped command surfaces; every test calls it before its
/// first registry read, so the binary needs no test-install fallback.
fn install_surfaces() {
    tcl_catalogue::install().expect("the shipped surface set installs");
}
