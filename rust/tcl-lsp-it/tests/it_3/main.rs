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

//! `tcl-lsp-it` integration tests assigned to CI shard 3, one module per
//! former test binary, linked once instead of 9 times
//! (`scripts/dev/rust-test-binary-shards.tsv`). Add a test file here as a
//! module; a new top-level `tests/*.rs` is a binary of its own.

mod authoring_dialect_completion;
mod call_hierarchy;
#[path = "../common/registry.rs"]
mod common;
#[path = "../core_units/fixtures/document_symbols.rs"]
mod document_symbols_fixture;
#[path = "../common/edit_host.rs"]
mod edit_host;
mod hover_residual;
mod lsp_core_residual;
mod lsp_edit_workspace;
mod lsp_lens_links_symbols;
mod name_resolution;
mod oo_mro_parity;
mod selection_range;
#[path = "../common/token_host.rs"]
mod token_host;
