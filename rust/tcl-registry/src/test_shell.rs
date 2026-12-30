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

//! The shells Tcl and Tk build to test themselves.
//!
//! `make tcltest` links `tclsh` with Tcl's own C test commands (`testobj`,
//! `testchannel`, …), and Tk's `make tktest` does the same to `wish`. Each has
//! those commands from the start, provided as a package no other shell can
//! load. `tcltest` the shell is not `tcltest` the package, which is Tcl code
//! that every shell can require.

/// Each package of C test commands, and the shell that has it. Tcl renamed its
/// package in 9.0, and Tk in 9.0 with it.
const PACKAGES: &[(&str, &str)] = &[
    ("Tcltest", "tcltest"),
    ("tcl::test", "tcltest"),
    ("Tktest", "tktest"),
    ("tk::test", "tktest"),
];

/// The shell that has `package` built in, when it is one of these.
#[must_use]
pub fn test_shell_of_package(package: &str) -> Option<&'static str> {
    PACKAGES
        .iter()
        .find_map(|&(name, shell)| (name == package).then_some(shell))
}
