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

//! `iapps` command specifications.

#[path = "tmsh__add_help.rs"]
mod tmsh_add_help;
#[path = "tmsh__add_tabc.rs"]
mod tmsh_add_tabc;
#[path = "tmsh__begin_transaction.rs"]
mod tmsh_begin_transaction;
#[path = "tmsh__builtin_help.rs"]
mod tmsh_builtin_help;
#[path = "tmsh__builtin_tabc.rs"]
mod tmsh_builtin_tabc;
#[path = "tmsh__cancel_transaction.rs"]
mod tmsh_cancel_transaction;
#[path = "tmsh__cd.rs"]
mod tmsh_cd;
#[path = "tmsh__clear_screen.rs"]
mod tmsh_clear_screen;
#[path = "tmsh__commit_transaction.rs"]
mod tmsh_commit_transaction;
#[path = "tmsh__create.rs"]
mod tmsh_create;
#[path = "tmsh__delete.rs"]
mod tmsh_delete;
#[path = "tmsh__display.rs"]
mod tmsh_display;
#[path = "tmsh__display_threshold.rs"]
mod tmsh_display_threshold;
#[path = "tmsh__get_config.rs"]
mod tmsh_get_config;
#[path = "tmsh__get_field_names.rs"]
mod tmsh_get_field_names;
#[path = "tmsh__get_field_value.rs"]
mod tmsh_get_field_value;
#[path = "tmsh__get_name.rs"]
mod tmsh_get_name;
#[path = "tmsh__get_status.rs"]
mod tmsh_get_status;
#[path = "tmsh__get_type.rs"]
mod tmsh_get_type;
#[path = "tmsh__include.rs"]
mod tmsh_include;
#[path = "tmsh__list.rs"]
mod tmsh_list;
#[path = "tmsh__log.rs"]
mod tmsh_log;
#[path = "tmsh__log_dest.rs"]
mod tmsh_log_dest;
#[path = "tmsh__log_level.rs"]
mod tmsh_log_level;
#[path = "tmsh__modify.rs"]
mod tmsh_modify;
#[path = "tmsh__pwd.rs"]
mod tmsh_pwd;
#[path = "tmsh__reset_stats.rs"]
mod tmsh_reset_stats;
#[path = "tmsh__show.rs"]
mod tmsh_show;
#[path = "tmsh__stateless.rs"]
mod tmsh_stateless;
#[path = "tmsh__version.rs"]
mod tmsh_version;

use tcl_registry::spec::CommandSpec;

/// Return the tmsh command specifications.
#[must_use]
pub fn tmsh_command_specs() -> Vec<CommandSpec> {
    vec![
        tmsh_add_help::spec(),
        tmsh_add_tabc::spec(),
        tmsh_begin_transaction::spec(),
        tmsh_builtin_help::spec(),
        tmsh_builtin_tabc::spec(),
        tmsh_cancel_transaction::spec(),
        tmsh_cd::spec(),
        tmsh_clear_screen::spec(),
        tmsh_commit_transaction::spec(),
        tmsh_create::spec(),
        tmsh_delete::spec(),
        tmsh_display::spec(),
        tmsh_display_threshold::spec(),
        tmsh_get_config::spec(),
        tmsh_get_field_names::spec(),
        tmsh_get_field_value::spec(),
        tmsh_get_name::spec(),
        tmsh_get_status::spec(),
        tmsh_get_type::spec(),
        tmsh_include::spec(),
        tmsh_list::spec(),
        tmsh_log::spec(),
        tmsh_log_dest::spec(),
        tmsh_log_level::spec(),
        tmsh_modify::spec(),
        tmsh_pwd::spec(),
        tmsh_reset_stats::spec(),
        tmsh_show::spec(),
        tmsh_stateless::spec(),
        tmsh_version::spec(),
    ]
}

static IAPPS_VIEW: [tcl_registry::SurfaceView; 1] = [tcl_registry::SurfaceView {
    layer: tcl_dialect::model::SurfaceLayer::Package("iapps"),
    filter: |_| true,
    cell: tcl_registry::SpecCell::new(),
}];

/// The tmsh command surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "tmsh",
    label: "F5 tmsh",
    blurb: "The tmsh shell command surface.",
    source_dir: "rust/tcl-lib-tmsh/src",
    specs: tcl_registry::SpecSource::Built(tmsh_command_specs),
    placement: tcl_registry::Placement::Layer(tcl_dialect::model::SurfaceLayer::Package("tmsh")),
    views: &IAPPS_VIEW,
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};

pub mod tmsh_syntax;
