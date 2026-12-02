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

//! Jim lappend command.

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

pub fn jim_spec() -> CommandSpec {
    let mut command = tcl_dialect_tcl::jim_base::lappend();
    command.surface = Some(tcl_dialect::surface![SpecSurface::core_in(
        tcl_dialect::model::Family::Jim,
        &[("0.84", None)]
    )]);
    static FORMS: std::sync::OnceLock<Box<[tcl_registry::forms::CommandForm]>> =
        std::sync::OnceLock::new();
    command.command_forms = FORMS.get_or_init(|| {
        let mut form = command.command_forms[0].clone();
        form.arg_types = Some(&[]);
        vec![form].into_boxed_slice()
    });
    command
}
