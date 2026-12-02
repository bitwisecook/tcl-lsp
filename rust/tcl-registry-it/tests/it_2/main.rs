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

//! `tcl-registry` integration tests assigned to CI shard 2, one module per
//! former test binary, linked once instead of 4 times
//! (`scripts/dev/rust-test-binary-shards.tsv`). Add a test file here as a
//! module; a new top-level `tests/*.rs` is a binary of its own.

mod argparse_surface;
mod bpf_surface;
mod expect_surface;
mod f5_surface;
mod iapp_metadata;
mod irules_corpus;
mod irules_event_facts;
mod irules_events;
mod irules_evidence;
mod irules_policy;
mod irules_profiles;
mod irules_registry;
mod irules_taint;
mod itcl_surface;
mod name_lookup_issue_witnesses;
mod provider_relation;
mod snapshot;
mod spectcl_surface;
mod tabulation_plan;
mod thread_surface;
mod ticklecharts_surface;
mod tk_instance_descriptor;
mod tk_surface;
mod tmsh_syntax;

/// Install the shipped surfaces before a test's first registry read.
fn install_surfaces() {
    tcl_catalogue::install().expect("the shipped surface set installs");
}

mod tk_text;

mod tk_ttk_notebook;

mod tk_tk_cmd;

mod tk_winfo;

mod tk_script_timing;
mod tk_ttk_treeview;
mod tk_variable_projection;
