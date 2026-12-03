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

//! Source positions and editor session values shared by IDE features.

pub mod dispatch_regions;
pub mod document_floor;
pub mod executable_regions;
pub mod expr_context;
pub mod format_template;
pub mod inert_text;
pub mod oo_body;
pub mod original_context;
pub mod original_invocation;
pub mod pattern_components;
pub mod positions;
pub mod source_declaration;
pub mod source_structure;
pub mod source_walk;
pub mod wire_session;
pub use source_structure::{SourceSyntaxCoverage, SourceSyntaxCoverageApplicability};
