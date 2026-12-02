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

#[path = "iapp__apm_config.rs"]
mod iapp_apm_config;
#[path = "iapp__conf.rs"]
mod iapp_conf;
#[path = "iapp__debug.rs"]
mod iapp_debug;
#[path = "iapp__destination.rs"]
mod iapp_destination;
#[path = "iapp__downgrade.rs"]
mod iapp_downgrade;
#[path = "iapp__downgrade_template.rs"]
mod iapp_downgrade_template;
#[path = "iapp__get_items.rs"]
mod iapp_get_items;
#[path = "iapp__is.rs"]
mod iapp_is;
#[path = "iapp__make_safe_password.rs"]
mod iapp_make_safe_password;
#[path = "iapp__pool_members.rs"]
mod iapp_pool_members;
#[path = "iapp__substa.rs"]
mod iapp_substa;
#[path = "iapp__template.rs"]
mod iapp_template;
#[path = "iapp__tmos_version.rs"]
mod iapp_tmos_version;
#[path = "iapp__upgrade.rs"]
mod iapp_upgrade;
#[path = "iapp__upgrade_template.rs"]
mod iapp_upgrade_template;
#[path = "script__help.rs"]
mod script_help;
#[path = "script__init.rs"]
mod script_init;
#[path = "script__run.rs"]
mod script_run;
#[path = "script__tabc.rs"]
mod script_tabc;

use tcl_registry::spec::CommandSpec;

/// Return the iapps command specifications.
#[must_use]
pub fn iapps_command_specs() -> Vec<CommandSpec> {
    vec![
        iapp_apm_config::spec(),
        iapp_conf::spec(),
        iapp_debug::spec(),
        iapp_destination::spec(),
        iapp_downgrade::spec(),
        iapp_downgrade_template::spec(),
        iapp_get_items::spec(),
        iapp_is::spec(),
        iapp_make_safe_password::spec(),
        iapp_pool_members::spec(),
        iapp_substa::spec(),
        iapp_template::spec(),
        iapp_tmos_version::spec(),
        iapp_upgrade::spec(),
        iapp_upgrade_template::spec(),
        script_help::spec(),
        script_init::spec(),
        script_run::spec(),
        script_tabc::spec(),
    ]
}

/// The iapps command surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "iapps",
    label: "F5 iApps",
    blurb: "The iApps templating surface.",
    source_dir: "rust/tcl-lib-iapps/src",
    specs: tcl_registry::SpecSource::Built(iapps_command_specs),
    placement: tcl_registry::Placement::Layer(tcl_dialect::model::SurfaceLayer::Package("iapps")),
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};

pub mod iapp_metadata;
