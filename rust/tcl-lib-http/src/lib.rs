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

#[path = "http__cleanup.rs"]
mod http_cleanup;
#[path = "http__code.rs"]
mod http_code;
#[path = "http__config.rs"]
mod http_config;
#[path = "http__data.rs"]
mod http_data;
#[path = "http__error.rs"]
mod http_error;
#[path = "http__formatquery.rs"]
mod http_formatquery;
#[path = "http__geturl.rs"]
mod http_geturl;
#[path = "http__meta.rs"]
mod http_meta;
#[path = "http__ncode.rs"]
mod http_ncode;
#[path = "http__posterror.rs"]
mod http_posterror;
#[path = "http__quotestring.rs"]
mod http_quotestring;
#[path = "http__reasonphrase.rs"]
mod http_reasonphrase;
#[path = "http__register.rs"]
mod http_register;
#[path = "http__registererror.rs"]
mod http_registererror;
#[path = "http__requestheaders.rs"]
mod http_requestheaders;
#[path = "http__requestheadervalue.rs"]
mod http_requestheadervalue;
#[path = "http__requestline.rs"]
mod http_requestline;
#[path = "http__reset.rs"]
mod http_reset;
#[path = "http__responsebody.rs"]
mod http_responsebody;
#[path = "http__responsecode.rs"]
mod http_responsecode;
#[path = "http__responseheaders.rs"]
mod http_responseheaders;
#[path = "http__responseheadervalue.rs"]
mod http_responseheadervalue;
#[path = "http__responseinfo.rs"]
mod http_responseinfo;
#[path = "http__responseline.rs"]
mod http_responseline;
#[path = "http__size.rs"]
mod http_size;
#[path = "http__status.rs"]
mod http_status;
#[path = "http__unregister.rs"]
mod http_unregister;
#[path = "http__wait.rs"]
mod http_wait;

mod reference_library_helpers;

use tcl_registry::spec::CommandSpec;

/// Return the command specifications for this surface.
#[must_use]
pub fn command_specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.push(http_cleanup::spec());
    specs.push(http_code::spec());
    specs.push(http_config::spec());
    specs.push(http_data::spec());
    specs.push(http_error::spec());
    specs.push(http_formatquery::spec());
    specs.push(http_geturl::spec());
    specs.push(http_meta::spec());
    specs.push(http_ncode::spec());
    specs.push(http_posterror::spec());
    specs.push(http_quotestring::spec());
    specs.push(http_reasonphrase::spec());
    specs.push(http_register::spec());
    specs.push(http_registererror::spec());
    specs.push(http_requestheaders::spec());
    specs.push(http_requestheadervalue::spec());
    specs.push(http_requestline::spec());
    specs.push(http_reset::spec());
    specs.push(http_responsebody::spec());
    specs.push(http_responsecode::spec());
    specs.push(http_responseheaders::spec());
    specs.push(http_responseheadervalue::spec());
    specs.push(http_responseinfo::spec());
    specs.push(http_responseline::spec());
    specs.push(http_size::spec());
    specs.push(http_status::spec());
    specs.push(http_unregister::spec());
    specs.push(http_wait::spec());
    specs.push(reference_library_helpers::spec());
    specs
}

/// The bundled library surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "http",
    label: "Tcl http",
    blurb: "Commands shipped with Tcl.",
    source_dir: "rust/tcl-lib-http/src",
    specs: tcl_registry::SpecSource::Built(command_specs),
    placement: tcl_registry::Placement::Base,
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};
