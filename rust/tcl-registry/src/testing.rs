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

//! Installing a surface set from a test harness.
//!
//! A generic crate's tests take the surfaces they exercise as
//! dev-dependencies and install them here, with no edge to `tcl-catalogue`
//! ([rule 1](../../../docs/design/registry/registry-split/04-dependency-hygiene.md#how-generic-crates-choose-their-test-surfaces)).
//! A surface crate's own tests install itself and the surfaces it borrows
//! from the same way. The module is unconditional, not a feature, so a
//! dev-dependency never gives the crates above the core a second build; the
//! `crate-layer` gate, not the compiler, keeps it out of production use.

pub use crate::__testing_install as install;

/// Install the listed surfaces, in order, as the process's surface set and
/// return it: `tcl_registry::testing::install!(&tcl_dialect_tcl::SURFACE)`.
///
/// Every call in one test binary must list the same surfaces, as
/// [`install`](crate::install) requires.
///
/// # Panics
///
/// When the binary already installed a different list.
#[doc(hidden)]
#[macro_export]
macro_rules! __testing_install {
    ($($surface:expr),+ $(,)?) => {{
        static SURFACES: &[&$crate::Surface] = &[$($surface),+];
        match $crate::install(SURFACES) {
            Ok(set) => set,
            Err(conflict) => panic!("{conflict}"),
        }
    }};
}
