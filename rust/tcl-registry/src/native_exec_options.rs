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

//! Runtime exec switch selection from installed descriptors.

use tcl_cmd_core::{CmdError, platform::ExecSwitch, prefix::OptionTable};
use tcl_dialect::{DialectProfile, TclVersion, model::SpecSurface};

/// Resolve one leading `exec` word to its switch under `profile`, from the
/// switches this spec makes available there, matched exactly as C's
/// `TCL_EXACT` lookup does. Tcl 8.4 and 8.5 call the entry a "switch", 8.6
/// onward an "option".
///
/// # Errors
/// Tcl's bad-switch result for the active release.
pub fn resolve_exec_switch(
    profile: &'static DialectProfile,
    word: &str,
) -> Result<ExecSwitch, CmdError> {
    let query = Some(profile.surface_query());
    let available: Vec<&str> = crate::try_installed()
        .and_then(|set| set.surface("tcl"))
        .into_iter()
        .flat_map(crate::Surface::specs)
        .find(|spec| spec.name == "exec")
        .into_iter()
        .flat_map(|spec| spec.options)
        .filter(|option| option.supports_dialect(query, Some(SpecSurface::ALL_TCL)))
        .map(|option| option.name)
        .collect();
    let release = TclVersion::from_profile(profile).unwrap_or(TclVersion::V9_1);
    let noun = if release < TclVersion::V8_6 {
        "switch"
    } else {
        "option"
    };
    let index = OptionTable::exact_only(noun, &available).index_of_in(word.as_bytes(), release)?;
    Ok(match available[index] {
        "-ignorestderr" => ExecSwitch::IgnoreStderr,
        "-keepnewline" => ExecSwitch::KeepNewline,
        "-encoding" => ExecSwitch::Encoding,
        _ => ExecSwitch::EndOfSwitches,
    })
}
