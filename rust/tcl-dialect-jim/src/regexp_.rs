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

//! Jim regexp command.

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

/// Jim's actual switch table omits C Tcl's `-about`, independently of its
/// inherited Tcl 8.4 vocabulary. The nearest native row prevents that inherited
/// option from altering role, hazard or output layout selection.
pub fn jim_spec() -> CommandSpec {
    static OPTIONS: std::sync::OnceLock<Vec<OptionSpec>> = std::sync::OnceLock::new();
    let mut command = tcl_dialect_tcl::jim_base::regexp();
    command.surface = Some(tcl_dialect::surface![SpecSurface::core_in(
        tcl_dialect::model::Family::Jim,
        &[("0.84", None)]
    )]);
    command.options = OPTIONS.get_or_init(|| {
        command
            .options
            .iter()
            .filter(|option| option.name != "-about")
            .cloned()
            .collect()
    });
    command
}
