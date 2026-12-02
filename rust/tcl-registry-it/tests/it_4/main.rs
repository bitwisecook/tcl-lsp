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

//! `tcl-registry` integration tests assigned to CI shard 4, one module per
//! former test binary, linked once instead of 9 times
//! (`scripts/dev/rust-test-binary-shards.tsv`). Add a test file here as a
//! module; a new top-level `tests/*.rs` is a binary of its own.

mod command_evidence;
mod differential_fold;
mod keyword_abbreviations;
mod library_axis;
mod native_model_selection;
mod registry;
mod spec_pack_provenance;
mod spectcl_pack;
mod tcltest_specs;
mod tk_option_tables;
mod value_transfers;

/// Install the shipped surfaces before a test's first registry read.
fn install_surfaces() {
    tcl_catalogue::install().expect("the shipped surface set installs");
}
