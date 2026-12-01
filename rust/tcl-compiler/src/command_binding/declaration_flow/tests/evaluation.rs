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

//! Evaluated reports: retained inventory, missing reads, overwrites and zero-trip paths.

use super::*;

#[test]
fn declaration_substitution_keeps_exact_original_component_ranges() {
    let config = tcl_lexer::LexerConfig::default();
    for command in [
        "list [set x] ",
        "list \"[set x]\" ",
        "list \"before[set x]after\" ",
        "list pre[set x] ",
        "list [] ",
        "list [list [set x]] ",
    ] {
        let source = format!("# original prefix\n{command}");
        let base = u32::try_from(source.len() - command.len()).unwrap();
        let segment =
            tcl_source::segment::segment_commands_with_offset_and_config(command, base, config)
                .remove(0);
        let tokens =
            CommandTokens::from_segmented(&tcl_lexer::SourceMap::new(&source), config, &segment);
        let parts = match tokens.words().last().unwrap() {
            WordExpr::CommandSubstitution { spelling, source } => {
                vec![(spelling, source.span)]
            }
            WordExpr::Template { parts, .. } => parts
                .iter()
                .filter_map(|part| match part {
                    WordPart::CommandSubstitution { spelling, source } => {
                        Some((spelling, source.span))
                    }
                    _ => None,
                })
                .collect(),
            _ => panic!("original command component missing: {command}"),
        };
        assert_eq!(parts.len(), 1, "{command}");
        let (spelling, span) = parts[0];
        let site = CommandAllocationSite {
            source: Arc::new(tcl_names::origin::SourceOriginId::authored(&Arc::from(
                source.as_str(),
            ))),
            offset: base,
        };
        let mut events = Vec::new();
        Builder::substitution(spelling, span, &site, &mut events);
        let [Event::Script(script)] = events.as_slice() else {
            panic!("exact original component must retain its script: {command}");
        };
        assert_eq!(script.origin, site.source);
        assert_eq!(script.base(), span.start() + 1);
        assert_eq!(
            script.text.bytes(),
            &spelling.as_bytes()[1..spelling.len() - 1]
        );
        for changed in [
            tcl_lexer::Span::new(span.start(), span.end() + 1),
            tcl_lexer::Span::new(span.start(), span.end() - 1),
            tcl_lexer::Span::new(span.start() + 1, span.end()),
        ] {
            let mut events = Vec::new();
            Builder::substitution(spelling, changed, &site, &mut events);
            assert!(matches!(events.as_slice(), [Event::Unknown]), "{command}");
        }
    }
}
