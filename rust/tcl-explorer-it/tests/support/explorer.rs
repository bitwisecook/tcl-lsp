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

pub fn run_pipeline(source: &str, dialect: &str) -> tcl_explorer::ExplorerResult {
    let environment = tcl_registry::model::resolve_environment(dialect);
    let registry = tcl_registry::model::static_context_for_profile(environment.analyser_profile());
    let inputs = tcl_explorer::ExplorerInputs::new(
        dialect,
        registry.commands().facts(),
        environment.unit_profile(),
    );
    tcl_explorer::run_pipeline(source, &inputs)
}
