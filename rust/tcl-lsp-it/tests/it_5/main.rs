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

//! `tcl-lsp-it` integration tests assigned to CI shard 5, one module per
//! former test binary, linked once instead of 10 times
//! (`scripts/dev/rust-test-binary-shards.tsv`). Add a test file here as a
//! module; a new top-level `tests/*.rs` is a binary of its own.

mod are_tokenizer_consistency;
mod command_prefix_integration;
#[path = "../common/registry.rs"]
mod common;
mod datagroup_residual;
#[path = "../common/edit_host.rs"]
mod edit_host;
mod force_import_shadow_consumers;
mod issue_2507;
#[path = "../core_units/fixtures/linked_editing_range.rs"]
mod linked_editing_range_fixture;
mod lsp_providers;
mod mathfunc_and_word_recognition;
mod minify_residual;
mod minify_tclsh_parity;
#[path = "../common/rename_host.rs"]
mod rename_host;
mod semantic_tokens_residual;
mod stub_arg_roles;
#[path = "../common/token_host.rs"]
mod token_host;
