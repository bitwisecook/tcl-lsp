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

//! Command specification modules — one directory per dialect.
//!
//! The EDA vendor libraries are **not** here: `sdc_base` and the five vendor
//! packs ship as bundled `.tclspec` loadables under `specs/`, loaded by
//! `tcl-spectcl` (`docs/design/registry/spec-packs.md`, "the EDA vendor libraries ship
//! as bundled `.tclspec` loadables … so the loader path is exercised in
//! production from day one").

pub mod argparse;
pub mod bpf;
mod closed_evidence;
pub mod expect;
pub mod iapps;
pub mod irules;
pub mod itcl;
pub mod spectcl;
pub mod sslictcl;
pub mod stdlib;
pub mod tcl;
pub mod tcllib;
pub mod thread;
pub mod ticklecharts;
pub mod tk;

/// The surfaces still in this crate, which its own unit tests install when
/// they read the registry before any install. Entry points install
/// `tcl_catalogue::SHIPPED`; this list shrinks as item 264 moves each surface
/// to its own crate, and goes with the last one.
#[cfg(test)]
pub(crate) static IN_TREE: &[&crate::Surface] = &[
    &tcl::SURFACE,
    &stdlib::SURFACE,
    &tcllib::SURFACE,
    &argparse::SURFACE,
    &ticklecharts::SURFACE,
    &itcl::SURFACE,
    &thread::SURFACE,
    &tk::SURFACE,
    &expect::SURFACE,
    &bpf::SURFACE,
    &irules::SURFACE,
    &iapps::SURFACE,
    &spectcl::SURFACE,
    &sslictcl::SURFACE,
];
