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

//! Constant and passthrough returns, return-word classification and whether a call may return.

use super::*;

#[test]
fn return_word_classification_keeps_literal_names_and_selected_grammar() {
    let params = HashSet::from([
        "x".to_owned(),
        "{x}".to_owned(),
        "a:b".to_owned(),
        "arr".to_owned(),
        "cash$name".to_owned(),
        String::new(),
    ]);
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let config = tcl_lexer::LexerConfig::for_dialect(profile);
        for (raw, expected) in [
            ("$x", Some("x")),
            ("${cash$name}", Some("cash$name")),
            ("${}", Some("")),
            ("$a:b", None),
            ("${arr(k)}", None),
            ("$arr(k)", None),
            ("${{x}}", profile.starts_with("tcl9").then_some("{x}")),
        ] {
            let source = format!("return {raw}");
            let commands =
                tcl_source::segment::segment_commands_with_offset_and_config(&source, 0, config);
            let tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
                &tcl_lexer::SourceMap::new(&source),
                config,
                &commands[0],
            );
            let word = tokens.words().get(1);
            let actual = classify_return(Some(raw), false, word, None, &params, Some(config));
            match (actual, expected) {
                (ReturnKind::Passthrough(actual), Some(expected)) => {
                    assert_eq!(actual, expected);
                }
                (ReturnKind::Other, None) => {}
                _ => panic!("{profile}: {raw}"),
            }
            assert!(matches!(
                classify_return(Some(raw), false, word, None, &params, None),
                ReturnKind::Other,
            ));
        }
        assert!(matches!(
            classify_return(Some("$x"), true, None, None, &params, Some(config)),
            ReturnKind::Literal(value) if value.bytes == b"$x",
        ));
        assert!(matches!(
            classify_return(Some("$x"), true, None, None, &params, None),
            ReturnKind::Other,
        ));
    }
}
