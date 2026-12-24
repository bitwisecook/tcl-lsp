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

//! Native parse-error source extents, independent of execution permission.

/// C8.4 compiler context from the original remaining command and parser term.
/// A failed `Tcl_ParseCommand` spans to the supplied source end. Compilation
/// removes the terminator only when it is the final byte of that span.
/// The caller must supply independently proved parser geometry; this function
/// neither parses source nor attests a native parse failure.
#[must_use]
pub fn c84_compilation_command_extent(
    source: &[u8],
    command_start: usize,
    term: usize,
) -> Option<&[u8]> {
    if command_start > term || term >= source.len() {
        return None;
    }
    let end = if term == source.len() - 1 {
        term
    } else {
        source.len()
    };
    source.get(command_start..end)
}

/// The text `errorInfo` names for a command that starts at `command_start`
/// and does not parse, the parser having stopped at `term`.
#[must_use]
pub fn parse_failure_extent(
    version: tcl_dialect::TclVersion,
    source: &[u8],
    command_start: usize,
    term: usize,
) -> Option<&[u8]> {
    if version.parse_errors_name_remaining_source() {
        c84_compilation_command_extent(source, command_start, term)
    } else {
        source.get(command_start..=term)
    }
}

#[cfg(test)]
mod tests {
    use super::parse_failure_extent;
    use tcl_dialect::TclVersion;

    #[test]
    fn a_parse_failure_names_the_text_each_release_logs() {
        for (source, term, before_86, from_86) in [
            ("puts \"a", 5, "puts \"a", "puts \""),
            ("puts \"", 5, "puts ", "puts \""),
            ("list {a}b", 8, "list {a}", "list {a}b"),
        ] {
            for version in TclVersion::ALL {
                let expected = if version < TclVersion::V8_6 {
                    before_86
                } else {
                    from_86
                };
                assert_eq!(
                    parse_failure_extent(version, source.as_bytes(), 0, term),
                    Some(expected.as_bytes()),
                    "{source} on {version:?}"
                );
            }
        }
    }
}
