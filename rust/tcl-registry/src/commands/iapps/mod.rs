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

#![allow(non_snake_case)]

mod iapp__apm_config;
mod iapp__conf;
mod iapp__debug;
mod iapp__destination;
mod iapp__downgrade;
mod iapp__downgrade_template;
mod iapp__get_items;
mod iapp__is;
mod iapp__make_safe_password;
mod iapp__pool_members;
mod iapp__substa;
mod iapp__template;
mod iapp__tmos_version;
mod iapp__upgrade;
mod iapp__upgrade_template;
mod script__help;
mod script__init;
mod script__run;
mod script__tabc;
mod tmsh__add_help;
mod tmsh__add_tabc;
mod tmsh__begin_transaction;
mod tmsh__builtin_help;
mod tmsh__builtin_tabc;
mod tmsh__cancel_transaction;
mod tmsh__cd;
mod tmsh__clear_screen;
mod tmsh__commit_transaction;
mod tmsh__create;
mod tmsh__delete;
mod tmsh__display;
mod tmsh__display_threshold;
mod tmsh__get_config;
mod tmsh__get_field_names;
mod tmsh__get_field_value;
mod tmsh__get_name;
mod tmsh__get_status;
mod tmsh__get_type;
mod tmsh__include;
mod tmsh__list;
mod tmsh__log;
mod tmsh__log_dest;
mod tmsh__log_level;
mod tmsh__modify;
mod tmsh__pwd;
mod tmsh__reset_stats;
mod tmsh__show;
mod tmsh__stateless;
mod tmsh__version;

use crate::spec::CommandSpec;

/// Return all `iapps` command specifications.
#[must_use]
pub fn iapps_command_specs() -> Vec<CommandSpec> {
    vec![
        iapp__apm_config::spec(),
        iapp__conf::spec(),
        iapp__debug::spec(),
        iapp__destination::spec(),
        iapp__downgrade::spec(),
        iapp__downgrade_template::spec(),
        iapp__get_items::spec(),
        iapp__is::spec(),
        iapp__make_safe_password::spec(),
        iapp__pool_members::spec(),
        iapp__substa::spec(),
        iapp__template::spec(),
        iapp__tmos_version::spec(),
        iapp__upgrade::spec(),
        iapp__upgrade_template::spec(),
        script__help::spec(),
        script__init::spec(),
        script__run::spec(),
        script__tabc::spec(),
        tmsh__add_help::spec(),
        tmsh__add_tabc::spec(),
        tmsh__begin_transaction::spec(),
        tmsh__builtin_help::spec(),
        tmsh__builtin_tabc::spec(),
        tmsh__cancel_transaction::spec(),
        tmsh__cd::spec(),
        tmsh__clear_screen::spec(),
        tmsh__commit_transaction::spec(),
        tmsh__create::spec(),
        tmsh__delete::spec(),
        tmsh__display::spec(),
        tmsh__display_threshold::spec(),
        tmsh__get_config::spec(),
        tmsh__get_field_names::spec(),
        tmsh__get_field_value::spec(),
        tmsh__get_name::spec(),
        tmsh__get_status::spec(),
        tmsh__get_type::spec(),
        tmsh__include::spec(),
        tmsh__list::spec(),
        tmsh__log::spec(),
        tmsh__log_dest::spec(),
        tmsh__log_level::spec(),
        tmsh__modify::spec(),
        tmsh__pwd::spec(),
        tmsh__reset_stats::spec(),
        tmsh__show::spec(),
        tmsh__stateless::spec(),
        tmsh__version::spec(),
    ]
}

/// Whether `spec` is on the `tmsh::` surface: the specs `iapps_command_specs`
/// shares with a tmsh script, which the tmsh shell's layer loads without the
/// iApp-only surface.
#[must_use]
pub fn is_tmsh_spec(spec: &CommandSpec) -> bool {
    spec.name.starts_with("tmsh::")
}

/// The `iapps` command surface.
pub static SURFACE: crate::Surface = crate::Surface {
    id: "iapps",
    label: "F5 iApps & tmsh",
    blurb: "The iApps templating surface and the tmsh:: commands it shares with the shell.",
    source_dir: "rust/tcl-registry/src/commands/iapps",
    specs: crate::SpecSource::Built(iapps_command_specs),
    placement: crate::Placement::Layer(tcl_dialect::model::SurfaceLayer::Package("iapps")),
    views: &TMSH_VIEWS,
    hooks: &crate::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: crate::SpecCell::new(),
};

/// The tmsh shell's own layer: the `tmsh::` surface shared with iApps,
/// without the iApp-only commands.
static TMSH_VIEWS: [crate::SurfaceView; 1] = [crate::SurfaceView {
    layer: tcl_dialect::model::SurfaceLayer::Package("tmsh"),
    filter: is_tmsh_spec,
    cell: crate::SpecCell::new(),
}];
