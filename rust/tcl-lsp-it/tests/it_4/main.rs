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

//! `tcl-lsp-it` integration tests assigned to CI shard 4, one module per
//! former test binary, linked once instead of 9 times
//! (`scripts/dev/rust-test-binary-shards.tsv`). Add a test file here as a
//! module; a new top-level `tests/*.rs` is a binary of its own.

mod code_actions_depth;
mod command_table_mutation;
#[path = "../common/registry.rs"]
mod common;
mod completion_residual;
#[path = "../common/edit_host.rs"]
mod edit_host;
mod folding;
mod formatting_engine_residual;
#[path = "../common/formatting.rs"]
mod formatting_host;
mod formatting_keywords;
mod hover_completion;
mod inlay_hints;
mod lsp_navigation;
#[path = "../common/rename_host.rs"]
mod rename_host;
