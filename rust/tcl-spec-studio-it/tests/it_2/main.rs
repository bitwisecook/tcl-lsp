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

//! `tcl-spec-studio`'s registry-reading tests, through its public API.

mod corpus_registry;
mod coverage_registry;
mod draft_registry;
mod environment_registry;
mod examples_registry;
mod infer_registry;
mod name_lookup_issue_witnesses;
mod reference_doc;
mod render_rs_registry;
mod render_spectcl_registry;
mod render_sweep;
mod sample_registry;
mod store_registry;
mod studio_registry;

/// Installs the shipped command surfaces; every test calls it before its
/// first registry read.
fn install_surfaces() {
    tcl_registry::install_shipped().expect("the shipped surface set installs");
}
