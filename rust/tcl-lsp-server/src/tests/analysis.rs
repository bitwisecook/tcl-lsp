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

//! Fresh analysis seeds, the configured analyser and the dialect registry.

use tcl_diagnostics::analyser::Analyser;

use super::*;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn fresh_analysis_driver_preserves_native_send_boundary() {
    fn require_send<T: Send>() {}

    require_send::<Analyser>();
    require_send::<Arc<tcl_compiler::compilation_unit::CompilationUnit>>();
    require_send::<Box<FreshAnalysisDriver>>();
}
