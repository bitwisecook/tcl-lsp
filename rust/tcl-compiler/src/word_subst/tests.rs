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

/// The value emitter needs the exact inner word forms for a whole nested
/// substitution, while a braced outer word must still decline.
#[test]
fn unpositioned_nested_words_preserve_their_source_provenance() {
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let profile = tcl_registry::model::ingress::resolve_environment(engine).unit_profile();
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        let spelling = r#"[f "$x[child]" [child]]"#;
        let site = SourceSite::opaque(Span::new(400, 424));
        let tokens = nested_command_words(spelling, &site, config).unwrap();
        assert!(
            tokens
                .words()
                .iter()
                .all(|word| word.source().provenance == Provenance::Opaque),
            "{engine}"
        );
        let WordExpr::Template { parts, .. } = &tokens.words()[1] else {
            panic!("{engine}: quoted template")
        };
        for part in parts {
            let source = match part {
                WordPart::Text { source, .. }
                | WordPart::Variable { source, .. }
                | WordPart::CommandSubstitution { source, .. }
                | WordPart::Opaque { source, .. } => source,
            };
            assert_eq!(source.provenance, Provenance::Opaque, "{engine}");
        }
        let child = whole_word_command_tokens(&tokens.words()[2], config).unwrap();
        assert_eq!(
            child.words()[0].source().provenance,
            Provenance::Opaque,
            "{engine}"
        );
        let original =
            nested_command_words(spelling, &SourceSite::source(site.span), config).unwrap();
        assert!(
            original
                .words()
                .iter()
                .all(|word| word.source().provenance == Provenance::Source),
            "{engine}"
        );
        assert_eq!(original.words()[0].source().span.start(), 401, "{engine}");
    }
}
