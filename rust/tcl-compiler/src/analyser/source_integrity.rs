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

//! Diagnostics derived from the Unicode source text itself.
//!
//! These checks belong below the LSP/CLI/MCP adapters: every consumer of the
//! analyser must see the same security verdict, and non-Tcl adapters can reuse
//! the pure producer without copying the Unicode table or the message. The
//! producer filters nothing: directives and disabled codes are the policy
//! step's.

use tcl_core_types::{DiagCode, Severity};
use tcl_lexer::Span;

use super::confusables_table::bidi_control_name;
use super::types::Diagnostic;

/// W305 — bidirectional formatting controls anywhere in `source`.
///
/// This is a whole-source scan because a Trojan Source control changes how the
/// surrounding text renders even in a comment or between tokens. Ordinary
/// right-to-left content and directional marks are not in the canonical table
/// and therefore remain silent.
#[must_use]
pub fn bidi_control_diagnostics(source: &str) -> Vec<Diagnostic> {
    source
        .char_indices()
        .filter_map(|(offset, ch)| {
            let name = bidi_control_name(ch)?;
            let start = u32::try_from(offset).unwrap_or(u32::MAX);
            let len = u32::try_from(ch.len_utf8()).unwrap_or(0);
            Some(crate::analyser::types::Diagnostic::new(
    DiagCode::W305,
    Span::new(start, start.saturating_add(len)),
    format!(
                    "Bidirectional formatting control U+{:04X} {name} — this makes the surrounding \
                     source render in a different order from the one it is parsed and executed in, \
                     so a reviewer can approve code that does something other than what their editor \
                     showed them (Trojan Source, CVE-2021-42574). Remove it, or write the text with \
                     an escape (`\\u{:04X}`) if the character is genuinely part of the data.",
                    ch as u32, ch as u32,
                ),
    Severity::Error,
))
        })
        .collect()
}

/// Flag the first character beyond the conservative source-size threshold.
pub(super) fn irule_source_size_diagnostic(source: &str) -> Option<Diagnostic> {
    const MAX_RULE_BYTES: usize = 65_520;
    if source.len() <= MAX_RULE_BYTES {
        return None;
    }
    // The first excess byte can fall inside a multibyte character. Highlight
    // that complete character, using the original buffer's byte offsets.
    let mut offset = MAX_RULE_BYTES;
    while !source.is_char_boundary(offset) {
        offset -= 1;
    }
    let ch = source[offset..].chars().next()?;
    let start = u32::try_from(offset).ok()?;
    let end = u32::try_from(offset + ch.len_utf8()).ok()?;
    Some(Diagnostic::new(
        DiagCode::Irule2201,
        Span::new(start, end),
        format!(
            "iRule source exceeds {MAX_RULE_BYTES} UTF-8 bytes and may exceed the BIG-IP storage limit after loading"
        ),
        Severity::Warning,
    ))
}

#[cfg(test)]
mod tests {
    use super::irule_source_size_diagnostic;
    use tcl_lexer::Span;

    #[test]
    fn size_marks_the_character_containing_the_first_excess_byte() {
        assert!(irule_source_size_diagnostic(&"a".repeat(65_520)).is_none());
        let ascii = format!("{}a", "a".repeat(65_520));
        assert_eq!(
            irule_source_size_diagnostic(&ascii).unwrap().span,
            Span::new(65_520, 65_521)
        );
        let unicode = format!("{}😀", "a".repeat(65_519));
        assert_eq!(
            irule_source_size_diagnostic(&unicode).unwrap().span,
            Span::new(65_519, 65_523)
        );
    }
}
