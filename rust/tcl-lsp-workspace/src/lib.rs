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

//! Workspace source discovery and bounded scan workers.

// Scan tasks carry the compiler's nested analysis and source-evidence types.
#![recursion_limit = "256"]

pub mod command_resolution;
pub mod pack_configuration;
pub mod pack_publication;
pub mod pack_registrations;
pub mod package_database;
mod scan_analysis;
mod scan_candidates;
mod scan_tasks;
pub mod source_graph;
pub mod studio_source;
pub mod watched_files;

pub use scan_analysis::{
    ScannedDocument, WorkspaceScanCandidate, WorkspaceScanUnavailable, WorkspaceScanWorker,
};
pub use scan_candidates::collect_tcl_files;
pub use scan_tasks::WorkspaceScanTaskWindow;

/// Emit the workspace scan trace when `TCL_LSP_TRACE_WORKSPACE_SCAN` is set.
#[macro_export]
macro_rules! workspace_scan_trace {
    ($($arg:tt)*) => {
        if std::env::var_os("TCL_LSP_TRACE_WORKSPACE_SCAN").is_some() {
            eprintln!("[workspace_scan] {}", format_args!($($arg)*));
        }
    };
}
