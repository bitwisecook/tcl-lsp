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

//! Shared command-line options for Tcl's subst command.

use tcl_dialect::TclVersion;

use crate::prefix::OptionTable;

const NEGATED: [&str; 3] = ["-nobackslashes", "-nocommands", "-novariables"];
const BOTH: [&str; 6] = [
    "-backslashes",
    "-commands",
    "-variables",
    NEGATED[0],
    NEGATED[1],
    NEGATED[2],
];

/// The substitutions enabled for the outermost template.
pub struct Options {
    pub backslashes: bool,
    pub commands: bool,
    pub variables: bool,
}

/// The wrong-argument synopsis for the emulated Tcl release.
#[must_use]
pub fn usage(version: TclVersion) -> &'static str {
    if version == TclVersion::V9_1 {
        "subst ?-backslashes? ?-commands? ?-variables? ?-nobackslashes? ?-nocommands? ?-novariables? string"
    } else {
        "subst ?-nobackslashes? ?-nocommands? ?-novariables? string"
    }
}

/// The option names `subst` accepts under `version`: Tcl 9.1 adds the
/// positive spellings ahead of the negated ones.
#[must_use]
pub fn option_names(version: TclVersion) -> &'static [&'static str] {
    if version == TclVersion::V9_1 {
        &BOTH
    } else {
        &NEGATED
    }
}

/// How `subst` words the fault `message` of a `[…]` that does not parse. 8.4
/// evaluates the script there and then, and reports only that it found no `]`.
#[must_use]
pub fn bracket_fault(version: TclVersion, message: &'static str) -> &'static str {
    if version < TclVersion::V8_5 {
        "missing close-bracket"
    } else {
        message
    }
}

/// Parse the options preceding the template.
///
/// # Errors
/// An unknown or ambiguous option, or a mixture of positive and negative options.
pub fn options<O: AsRef<[u8]>>(
    version: TclVersion,
    words: impl IntoIterator<Item = O>,
) -> Result<Options, Vec<u8>> {
    let positive_available = version == TclVersion::V9_1;
    let table = OptionTable::abbreviating("option", option_names(version));
    let mut positive = 0;
    let mut negative = 0;
    for word in words {
        let index = table.index_of(word.as_ref())?;
        if positive_available && index < NEGATED.len() {
            positive |= 1 << index;
        } else {
            negative |= 1 << (index % NEGATED.len());
        }
    }
    if positive != 0 && negative != 0 {
        return Err(b"cannot combine positive and negative options".to_vec());
    }
    let enabled = if positive == 0 { !negative } else { positive };
    Ok(Options {
        backslashes: enabled & 1 != 0,
        commands: enabled & 2 != 0,
        variables: enabled & 4 != 0,
    })
}
