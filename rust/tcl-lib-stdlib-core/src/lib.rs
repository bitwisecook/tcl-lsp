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

//! Tcl bundled library command specifications.

mod gettimes;
mod history;
mod lgen;
mod lstring;
mod noop;
mod pkg_mkindex;
mod reference_library_helpers;
mod tcl_endofword;
mod tcl_startofnextword;
mod tcl_startofpreviousword;
#[path = "tcl__tm__path.rs"]
mod tcl_tm_path;
#[path = "tcl__tm__roots.rs"]
mod tcl_tm_roots;
mod tcl_wordbreakafter;
mod tcl_wordbreakbefore;

use tcl_registry::spec::CommandSpec;

/// Return the command specifications for this surface.
#[must_use]
pub fn command_specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.push(gettimes::spec());
    specs.push(history::spec());
    specs.push(lgen::spec());
    specs.push(lstring::spec());
    specs.push(noop::spec());
    specs.push(pkg_mkindex::spec());
    specs.extend(reference_library_helpers::specs());
    specs.push(tcl_tm_path::spec());
    specs.extend(tcl_tm_path::member_specs());
    specs.push(tcl_tm_roots::spec());
    specs.push(tcl_endofword::spec());
    specs.push(tcl_startofnextword::spec());
    specs.push(tcl_startofpreviousword::spec());
    specs.push(tcl_wordbreakafter::spec());
    specs.push(tcl_wordbreakbefore::spec());
    specs
}

/// The bundled library surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "stdlib-core",
    label: "Tcl stdlib-core",
    blurb: "Commands shipped with Tcl.",
    source_dir: "rust/tcl-lib-stdlib-core/src",
    specs: tcl_registry::SpecSource::Built(command_specs),
    placement: tcl_registry::Placement::Base,
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};
