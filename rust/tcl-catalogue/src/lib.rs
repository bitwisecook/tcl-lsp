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

//! The shipped command-surface list.
//!
//! Every entry point installs [`SHIPPED`] through [`install`] before its
//! first registry read, or, when it also links `tcl-spectcl`, the shipped
//! list plus Jim's `SpecTcl` surface through [`install_with!`]. Generic crates
//! never depend on this crate: they read whatever set the entry point
//! installed ([design](../../docs/design/registry/registry-split/03-extract-crates.md)).

use tcl_registry::{InstallConflict, Surface, SurfaceSet};

/// The surfaces every full-catalogue entry point installs, in install order.
pub static SHIPPED: &[&Surface] = &[
    &tcl_dialect_jim::PRE_SURFACE,
    &tcl_dialect_tcl::SURFACE,
    &tcl_dialect_jim::SURFACE,
    &tcl_lib_stdlib_core::SURFACE,
    &tcl_lib_http::SURFACE,
    &tcl_lib_msgcat::SURFACE,
    &tcl_lib_platform::SURFACE,
    &tcl_lib_safe::SURFACE,
    &tcl_lib_cookiejar::SURFACE,
    &tcl_lib_opt::SURFACE,
    &tcl_lib_platform_shell::SURFACE,
    &tcl_lib_tcltest::SURFACE,
    &tcl_lib_test_harness::SURFACE,
    &tcl_registry::commands::tcllib::SURFACE,
    &tcl_lib_argparse::SURFACE,
    &tcl_lib_ticklecharts::SURFACE,
    &tcl_lib_itcl::SURFACE,
    &tcl_lib_thread::SURFACE,
    &tcl_lib_tk::SURFACE,
    &tcl_lib_expect::SURFACE,
    &tcl_lib_bpf::SURFACE,
    &tcl_lib_irules::SURFACE,
    &tcl_lib_iapps::SURFACE,
    &tcl_lib_tmsh::SURFACE,
    &tcl_lib_spectcl::SURFACE,
    &tcl_lib_sslictcl::SURFACE,
];

/// Install [`SHIPPED`].
///
/// # Errors
///
/// [`InstallConflict`] when a different list is already installed.
pub fn install() -> Result<&'static SurfaceSet, InstallConflict> {
    tcl_registry::install(SHIPPED)
}

/// [`SHIPPED`] followed by `extra`, as an array of length `N`, which must be
/// `SHIPPED.len() + 1`. [`install_with!`] sizes and stores it.
///
/// # Panics
///
/// At compile time, when `N` is not `SHIPPED.len() + 1`.
#[must_use]
pub const fn with<const N: usize>(extra: &'static Surface) -> [&'static Surface; N] {
    assert!(N == SHIPPED.len() + 1, "N is SHIPPED.len() + 1");
    let mut surfaces = [extra; N];
    let mut index = 0;
    while index < SHIPPED.len() {
        surfaces[index] = SHIPPED[index];
        index += 1;
    }
    surfaces
}

/// Install [`SHIPPED`] plus one more surface, given as a `&'static Surface`
/// expression: `tcl_catalogue::install_with!(&tcl_spectcl::core_surfaces::JIM)`.
/// Evaluates to the `Result` of [`tcl_registry::install`]. Two call sites
/// naming the same surface install the same list.
#[macro_export]
macro_rules! install_with {
    ($extra:expr) => {{
        static SURFACES: [$crate::Entry; $crate::SHIPPED.len() + 1] = $crate::with($extra);
        $crate::install_list(&SURFACES)
    }};
}

/// One entry of an installed list, as [`install_with!`] names it.
#[doc(hidden)]
pub type Entry = &'static Surface;

#[doc(hidden)]
pub fn install_list(
    surfaces: &'static [&'static Surface],
) -> Result<&'static SurfaceSet, InstallConflict> {
    tcl_registry::install(surfaces)
}
