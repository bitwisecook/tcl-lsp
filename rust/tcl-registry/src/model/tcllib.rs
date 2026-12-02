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

//! Per-module tcllib package identity.
//!
//! tcllib is not one package. It is a distribution of ~140 independently
//! versioned modules, and the package layer takes that
//! literally: each module is its own [`Provider::Package`] with its own
//! version axis, its own **trains**, and its own Tcl-core requirement.
//! This table is the evidence layer for that claim — every row is read
//! out of the bundled `tmp/tcllib-2.0` sources, and the sweep at the
//! bottom of this module keeps the table well-formed.
//!
//! Each library surface supplies its own version trains, floor and evidence.
//! The registry looks them up in the surface set installed by its caller.

use tcl_dialect::model::SpecSurface;
use tcl_dialect::model::{VersionAxisId, VersionSet};

/// One tcllib module's package identity, as the bundled tcllib 2.0
/// sources state it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TcllibModule {
    /// The name a `package require` writes — **not** the module directory.
    /// The two differ for `oo::util` (directory `ooutil`) and `sha256`
    /// (directory `sha1`), which is why this is data rather than a path
    /// convention.
    pub package: &'static str,
    /// The version trains this module's `pkgIndex.tcl` offers, newest
    /// first. Each entry is a `package require` requirement spelling, so
    /// a bare `2.1.3` means `[2.1.3, 3)`.
    pub trains: &'static [&'static str],
    /// The module's declared Tcl-core floor as a ladder release
    /// (`"8.5"`, `"8.6"`), or `None` when the sources declare none.
    pub core_floor: Option<&'static str>,
    /// The source file the row was read from, under
    /// `tmp/tcllib-2.0/modules/`.
    pub evidence: &'static str,
}

/// The modelled tcllib module named `package`, when its surface is installed.
#[must_use]
pub fn tcllib_module(package: &str) -> Option<&'static TcllibModule> {
    crate::try_installed()?.library(package)
}

/// The applicability [`VersionSet`] of `package`'s declarations — the
/// union of its trains, on **its own** package axis.
///
/// `None` for a package the table does not carry (every non-tcllib
/// provider), which keeps [`crate::model::surface::declarations_for_spec`]
/// on the full-axis fallback there. The set is never empty and never a
/// single point: a train is a `package require` requirement, so even a
/// one-train module spans `[V, major+1)`.
#[must_use]
pub fn module_version_set(package: &str) -> Option<VersionSet> {
    let module = tcllib_module(package)?;
    VersionSet::from_requirements(VersionAxisId::package(package), module.trains).ok()
}

impl TcllibModule {
    /// The Tcl ladder bits `package`'s commands must be gated **out** of,
    /// because the module's own `package require Tcl` line excludes them.
    ///
    /// This is the §5.4 "package interplay" rule applied at ladder
    /// granularity: tcllib 2.0's `csv` cannot load on Tcl 8.4 at all, so
    /// offering `csv::split` under the `tcl8.4` environment over-reports
    /// availability — the D5 "oldest never over-reports" rule. `None` when
    /// the module states no floor, or names one at or below the ladder's
    /// oldest release.
    ///
    /// Deliberately a **subtraction on the core axis**, not a comparison
    /// between axes: the module's *own* version lives on its own axis (I2),
    /// and what is compared here is the module's declared Tcl requirement
    /// against the Tcl ladder.
    #[must_use]
    pub fn core_floor_surface(&self) -> &'static [SpecSurface] {
        match self.core_floor {
            Some("8.5") => SpecSurface::TCL85_PLUS,
            Some("8.6") => SpecSurface::TCL86_PLUS,
            Some("9.0") => SpecSurface::TCL90_PLUS,
            Some("9.1") => SpecSurface::TCL91,
            // "8.4" and anything the table does not spell: the whole ladder.
            _ => SpecSurface::ALL_TCL,
        }
    }
}
