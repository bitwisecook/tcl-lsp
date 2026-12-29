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
//! The usage each `file` subcommand names in an argument-count error.

use tcl_dialect::TclVersion;

use crate::error::CmdError;
use crate::prefix::OptionTable;

/// What an argument-count error of `file member` says should be written.
/// `None` for a word that is no `file` subcommand.
#[must_use]
pub fn usage(member: &str, version: TclVersion) -> Option<String> {
    let operands = match member {
        "attributes" if version >= TclVersion::V8_6 => "name ?-option value ...?",
        "attributes" => "name ?option? ?value? ?option value ...?",
        "atime" | "mtime" => "name ?time?",
        "channels" => "?pattern?",
        "copy" | "rename" if version >= TclVersion::V8_6 => {
            "?-option value ...? source ?source ...? target"
        }
        "copy" | "rename" => "?options? source ?source ...? target",
        "delete" => "?options? file ?file ...?",
        "home" => "?user?",
        "join" | "mkdir" => "name ?name ...?",
        "link" => "?-linktype? linkname ?target?",
        "lstat" | "stat" if version >= TclVersion::V9_0 => "name ?varName?",
        "lstat" | "stat" => "name varName",
        "normalize" if version < TclVersion::V8_6 => "filename",
        "separator" => "?name?",
        // Tcl 8.6 made each subcommand a command, and this one alone reports
        // its own name.
        "system" if version >= TclVersion::V8_6 => {
            return Some("::tcl::file::system name".to_owned());
        }
        "tempdir" => "?template?",
        "tempfile" => "?nameVar? ?template?",
        "tildeexpand" => "path",
        "volumes" => return Some("file volumes".to_owned()),
        "dirname" | "executable" | "exists" | "extension" | "isdirectory" | "isfile"
        | "nativename" | "normalize" | "owned" | "pathtype" | "readable" | "readlink"
        | "rootname" | "size" | "split" | "system" | "tail" | "type" | "writable" => "name",
        _ => return None,
    };
    Some(format!("file {member} {operands}"))
}

/// The error for `word`, which names no `file` subcommand of a release that has
/// the subcommands `members`.
#[must_use]
pub fn unknown_member(members: &[&str], word: &[u8], version: TclVersion) -> CmdError {
    if version >= TclVersion::V8_6 {
        let message =
            crate::ensemble::unknown_subcommand_message(members, word, true, b"::tcl::file");
        return CmdError::lookup(message, "SUBCOMMAND", word);
    }
    // Before `file` became an ensemble its table held `mtime` before `mkdir`.
    let mut table = members.to_vec();
    let place = |name| members.iter().position(|member| *member == name);
    if let (Some(mkdir), Some(mtime)) = (place("mkdir"), place("mtime")) {
        table.swap(mkdir, mtime);
    }
    let table = OptionTable::abbreviating("option", &table);
    table
        .index_of_in(word, version)
        .err()
        .unwrap_or_else(|| CmdError::new(""))
}

/// Whether `file member` takes no paths at all. `file delete` and `file
/// mkdir` ask for one before Tcl 8.6.
#[must_use]
pub fn admits_no_paths(member: &str, version: TclVersion) -> bool {
    version >= TclVersion::V8_6 || !matches!(member, "delete" | "mkdir")
}

#[cfg(test)]
mod tests {
    use super::{unknown_member, usage};
    use tcl_dialect::TclVersion::{V8_4, V8_6, V9_0};

    #[test]
    fn the_usage_follows_the_release() {
        for (member, version, expected) in [
            ("size", V8_4, "file size name"),
            ("normalize", V8_4, "file normalize filename"),
            ("normalize", V8_6, "file normalize name"),
            ("stat", V8_6, "file stat name varName"),
            ("stat", V9_0, "file stat name ?varName?"),
            ("system", V8_6, "::tcl::file::system name"),
            ("volumes", V9_0, "file volumes"),
        ] {
            assert_eq!(usage(member, version).as_deref(), Some(expected));
        }
        assert_eq!(usage("nope", V9_0), None);
    }

    #[test]
    fn an_unknown_subcommand_is_an_option_before_8_6() {
        let members = ["mkdir", "mtime", "tail"];
        for (word, version, expected) in [
            ("x", V8_4, "bad option \"x\": must be mtime, mkdir, or tail"),
            (
                "m",
                V8_4,
                "ambiguous option \"m\": must be mtime, mkdir, or tail",
            ),
            (
                "x",
                V8_6,
                "unknown or ambiguous subcommand \"x\": must be mkdir, mtime, or tail",
            ),
        ] {
            let message = unknown_member(&members, word.as_bytes(), version);
            assert_eq!(String::from_utf8_lossy(message.message_bytes()), expected);
        }
    }
}
