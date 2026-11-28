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

#[test]
fn original_source_schema_uses_retained_word_dialect_for_file_grammar() {
    // naming.core.original-document-link-selection
    // docs/design/analysis/name-resolution-proofs/original-document-link-selection.md
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        let source = "source {a $b [c].tcl}";
        let analysis = crate::analyser::Analyser::new().analyse(source, dialect);
        let config = analysis.body_lexer_config.unwrap();
        let command =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .remove(0);
        let words = source_registry_words(source, &analysis, &command).expect(dialect);
        let grammar = words
            .dialect
            .and_then(tcl_native_model::InvocationDialect::source_file_grammar)
            .expect(dialect);
        assert!(
            matches!(
                grammar.select_original(
                    words.arguments.len(),
                    words
                        .arguments
                        .first()
                        .and_then(|word| word.literal_bytes())
                ),
                tcl_native_model::source_file::SourceFileSelection::Selected(_)
            ),
            "{dialect}"
        );
        assert_eq!(
            words.arguments[0].literal_bytes(),
            Some(b"a $b [c].tcl".as_slice())
        );
        assert!(
            words.operands[0].as_ref().unwrap().input().is_some(),
            "{dialect}"
        );
        assert!(source_registry_words(&format!("#{source}"), &analysis, &command).is_none());
    }
}
