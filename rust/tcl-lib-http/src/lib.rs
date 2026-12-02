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
    vec![
        http_cleanup::spec(),
        http_code::spec(),
        http_config::spec(),
        http_data::spec(),
        http_error::spec(),
        http_formatquery::spec(),
        http_geturl::spec(),
        http_meta::spec(),
        http_ncode::spec(),
        http_posterror::spec(),
        http_quotestring::spec(),
        http_reasonphrase::spec(),
        http_register::spec(),
        http_registererror::spec(),
        http_requestheaders::spec(),
        http_requestheadervalue::spec(),
        http_requestline::spec(),
        http_reset::spec(),
        http_responsebody::spec(),
        http_responsecode::spec(),
        http_responseheaders::spec(),
        http_responseheadervalue::spec(),
        http_responseinfo::spec(),
        http_responseline::spec(),
        http_size::spec(),
        http_status::spec(),
        http_unregister::spec(),
        http_wait::spec(),
        reference_library_helpers::spec(),
    ]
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
