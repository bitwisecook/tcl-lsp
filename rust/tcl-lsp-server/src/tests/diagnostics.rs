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

//! The diagnostics pipeline, from scheduling to publication, and its workspace refinements.

use super::*;

#[path = "diagnostics/analysis_passes.rs"]
mod analysis_passes;
#[path = "diagnostics/closed_files.rs"]
mod closed_files;
#[path = "diagnostics/f5_models.rs"]
mod f5_models;
#[path = "diagnostics/package_refinement.rs"]
mod package_refinement;
#[path = "diagnostics/publisher.rs"]
mod publisher;
#[path = "diagnostics/report.rs"]
mod report;
#[path = "diagnostics/run.rs"]
mod run;
#[path = "diagnostics/scheduling.rs"]
mod scheduling;

fn has_code(diags: &[tower_lsp_server::ls_types::Diagnostic], code: &str) -> bool {
    diags.iter().any(|d| matches!(&d.code, Some(tower_lsp_server::ls_types::NumberOrString::String(c)) if c == code))
}
