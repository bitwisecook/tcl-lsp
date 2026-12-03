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

//! Workspace `source` graph helpers.
//!
//! A multi-file Tcl project commonly has an *entry* file that runs the
//! `package require`s and then `source`s its individual modules.  Those
//! modules use the required packages' commands without a `package require`
//! of their own, which the single-file W120 check would flag as missing (see
//! [`crate::package_resolver`] and the analyser's
//! `emit_missing_package_require_diagnostics`).
//!
//! To resolve that, the server builds a workspace-wide `source` graph from the
//! `source FILE` statements the analyser records per document, then lets a
//! module inherit the `package require`s of every file that (transitively)
//! `source`s it.  This module owns the two pure, filesystem-free pieces of that
//! resolution: the lexical path resolution ([`resolve_source_target`]) and the
//! reverse-reachability walk ([`ancestor_requires`]).  The server supplies the
//! URI ↔ path conversion, keeping this logic testable without any real files.
//!
//! # The two directions, and why both exist
//!
//! `source` is a two-way channel of facts, and the two directions answer
//! different questions:
//!
//! * **Down** ([`ancestor_requires`]) — *what did my callers
//!   already load before they ran me?*  A module `source`d by an entry file
//!   that required `Tk` may use `winfo` with no `package require` of its own.
//! * **Up** ([`descendant_requires`]) — *what did the files I
//!   `source` load on my behalf?*  `source tkFile.tcl` where `tkFile.tcl` does
//!   `package require Tk` makes `Tk` present in the sourcing file from that
//!   statement onward, exactly as if the `package require` had been written
//!   inline.  Verified against C Tcl 9.0.4: a `package present` before the
//!   `source` statement fails and after it succeeds, which is why the up
//!   direction is *placed* (carries the statement offset) while the down
//!   direction is not — an ancestor ran its whole prologue before entering us,
//!   so there is no position in *our* text to gate on.

#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
use std::path::{Path, PathBuf};

mod package_requirements;
mod source_paths;

pub use package_requirements::{
    PlacedRequire, PlacedRequirement, ancestor_prefer_latest_raised, ancestor_requirements,
    ancestor_requires, descendant_requirements, descendant_requires,
};
pub use source_paths::{
    ProjectSourceAssociation, conditional_project_source_target, project_source_association,
    relative_source_path, resolve_source_target, resolve_under,
};

pub(crate) use tcl_ide_names::source_graph::SourceOrderContext;
pub use tcl_ide_names::source_graph::{
    Placed, RunEdge, RunEdgeKind, RunOrder, RunPoint, SourceNavigationOrder,
    SourceNavigationOrderPurpose,
};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod project_source_action_tests;
