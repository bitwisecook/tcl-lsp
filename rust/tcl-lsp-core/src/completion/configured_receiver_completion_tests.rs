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

use super::*;

fn receiver_projection_for_fixture(
    source: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, bool)> {
    let image = tcl_lexer::SourceImage::document(source);
    let plan = tcl_lexer::native_script_words_in(
        image,
        tcl_lexer::Span::new(0, u32::try_from(source.len()).ok()?),
        config,
    )
    .ok()?;
    if plan.fatal_tail.is_some() {
        return None;
    }
    let [command] = plan.commands.as_slice() else {
        return None;
    };
    let [word] = command.words.as_slice() else {
        return None;
    };
    dispatch_receiver_of(word)
}

#[test]
fn configured_scalar_completion_projection_keeps_array_and_brace_boundaries() {
    // naming.consumer.original-receiver-completion-domain
    // docs/design/analysis/name-resolution-proofs/original-receiver-completion-domain.md
    let first = tcl_lexer::LexerConfig {
        braced_var: tcl_dialect::BracedVarStyle::FirstClose,
        ..tcl_lexer::LexerConfig::default()
    };
    let mut nested = first;
    nested.braced_var = tcl_dialect::BracedVarStyle::Tcl9Nesting;
    assert_eq!(strip_instance_var("${箱}", first), Some("箱".to_owned()));
    assert_eq!(
        strip_instance_var("${a{b}c}", nested),
        Some("a{b}c".to_owned())
    );
    assert!(strip_instance_var("${a{b}c}", first).is_none());
    assert_eq!(strip_instance_var("${a{b}", first), Some("a{b".to_owned()));
    assert!(strip_instance_var("${a{b}", nested).is_none());
    for config in [first, nested] {
        for head in [
            "${x}suffix",
            "$x-suffix",
            "${x}[list suffix]",
            "${x",
            "$arr(k)",
            "${arr(k)}",
            "$arr($k)",
            "$arr([list k])",
            "\\${x}",
            "$箱",
        ] {
            assert!(strip_instance_var(head, config).is_none(), "{head}");
        }
        assert_eq!(
            receiver_projection_for_fixture("${箱}", config),
            Some(("箱".to_owned(), true))
        );
        assert!(receiver_projection_for_fixture("${箱}suffix", config).is_none());
    }
}
