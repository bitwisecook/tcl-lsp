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

use std::sync::OnceLock;

static INSTALLED: OnceLock<()> = OnceLock::new();

/// Installs the shipped command surfaces; every test calls it before its
/// first registry read.
pub fn install_surfaces() {
    INSTALLED.get_or_init(|| {
        tcl_catalogue::install().expect("install shipped registry surfaces");
    });
}

/// A session over the embedded framework, with the surfaces it reads installed.
pub fn embedded_session() -> tcl_irule_test::live::LiveSession {
    install_surfaces();
    tcl_irule_test::live::LiveSession::embedded().expect("embedded framework")
}
