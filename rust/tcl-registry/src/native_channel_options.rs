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

//! Runtime channel option selection from installed descriptors.

use tcl_cmd_core::CmdError;
use tcl_cmd_core::channel::{ConfigOption, bad_channel_option};
use tcl_cmd_core::prefix::OptionTable;
use tcl_dialect::{DialectProfile, model::SpecSurface};
use tcl_native_model::native_channel_options::fconfigure_runtime_option;

/// Resolve an `fconfigure` option from the command registry's dialect-filtered
/// descriptors, returning the typed operation consumed by both runtimes.
///
/// Channel-driver-specific options remain in the registry but are excluded
/// here until a concrete runtime channel advertises the matching driver.
///
/// # Errors
/// Tcl's canonical bad/ambiguous-option result for the active profile.
pub fn resolve_fconfigure_option(
    profile: &'static DialectProfile,
    word: &str,
) -> Result<ConfigOption, CmdError> {
    let query = Some(profile.surface_query());
    let available: Vec<&str> = crate::try_installed()
        .and_then(|set| set.surface("tcl"))
        .into_iter()
        .flat_map(crate::Surface::specs)
        .find(|spec| spec.name == "fconfigure")
        .into_iter()
        .flat_map(|spec| spec.options)
        .filter(|option| {
            fconfigure_runtime_option(option.name).is_some()
                && option.supports_dialect(query, Some(SpecSurface::ALL_TCL))
        })
        .map(|option| option.name)
        .collect();
    let index = OptionTable::abbreviating("option", &available)
        .index_of_str(word)
        .map_err(|_| bad_channel_option(word, &available))?;
    Ok(fconfigure_runtime_option(available[index])
        .expect("runtime option list was filtered by this mapping"))
}
