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

//! Compatibility exports for source navigation and workspace path queries.

#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
use std::path::{Path, PathBuf};

pub use tcl_ide_workspace::source_graph::*;

pub(crate) use tcl_ide_names::source_graph::SourceOrderContext;
pub use tcl_ide_names::source_graph::{
    Placed, RunEdge, RunEdgeKind, RunOrder, RunPoint, SourceNavigationOrder,
    SourceNavigationOrderPurpose,
};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod project_source_action_tests;
