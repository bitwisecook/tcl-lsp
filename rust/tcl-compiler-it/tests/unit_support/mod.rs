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

//! Shared support for `tcl-compiler`'s unit tests that moved out of `src`
//! (item 264a). Every harness that holds a `unit_pNN` package includes this
//! module once:
//!
//! ```ignore
//! #[path = "../unit_support/mod.rs"]
//! mod unit_support;
//! ```
//!
//! Use these before writing a local copy; add a builder here only when two
//! packages need it. Everything goes through `tcl-compiler`'s public API.
//! Surfaces are installed by the harness's own `crate::install_surfaces()`,
//! which every moved test calls first.
//!
//! - [`builders`]: registry, analysis, diagnostic-code and compilation-unit
//!   builders for a source string and a dialect name.
//! - [`native_entry`]: a real interpreter's compilation entry, captured
//!   through `tcl-vm` (the in-crate `environment_ingress` test capture).
//! - [`provider_fixtures`]: explicit trusted-package entries (tcllib tree,
//!   graph, matrix, Snit, Itcl, tcltest, Tk) for analysis and lowering.

#![allow(dead_code, unused_imports)]

pub mod builders;
pub mod native_entry;
pub mod provider_fixtures;
pub mod p04_input;
