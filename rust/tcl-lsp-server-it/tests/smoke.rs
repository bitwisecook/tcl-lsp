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

//! Consolidated LSP smoke suite.

//! Each module drives the server over an in-memory LSP connection.

#![recursion_limit = "256"]

fn install() {
    tcl_registry::install_shipped().expect("install shipped surfaces");
}

#[path = "smoke/completion_smoke.rs"]
mod completion_smoke;
#[path = "smoke/definition_smoke.rs"]
mod definition_smoke;
#[path = "smoke/diagnostics_delivery_smoke.rs"]
mod diagnostics_delivery_smoke;
#[path = "smoke/document_symbols_smoke.rs"]
mod document_symbols_smoke;
#[path = "smoke/folding_smoke.rs"]
mod folding_smoke;
#[path = "smoke/hover_smoke.rs"]
mod hover_smoke;
#[path = "smoke/inlay_hint_smoke.rs"]
mod inlay_hint_smoke;
#[path = "smoke/signature_help_smoke.rs"]
mod signature_help_smoke;
