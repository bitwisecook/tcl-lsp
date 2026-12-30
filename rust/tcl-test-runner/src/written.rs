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

//! Where a file writes its tests.

use std::collections::HashMap;
use std::path::Path;

use tcl_compiler::analyser::Analyser;
use tcl_dialect::model::DEFAULT_ENVIRONMENT_ID;
use tcl_lexer::{Lexer, LexerConfig, LineIndex, TokenType};
use tcl_registry::DefinedSymbolKind;
use tcl_registry::model::ingress::resolve_environment;

/// Where a file writes a test, and what it says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub line: u32,
    pub description: Option<String>,
}

#[derive(Debug, Default)]
pub struct WrittenTests {
    named: HashMap<String, Written>,
    computed: Vec<(NamePattern, Written)>,
}

impl WrittenTests {
    pub fn read(path: &Path) -> Self {
        std::fs::read(path).map_or_else(
            |_| Self::default(),
            |bytes| Self::of(&String::from_utf8_lossy(&bytes)),
        )
    }

    fn of(source: &str) -> Self {
        let index = LineIndex::new(source);
        let analysis = Analyser::new().analyse(source, DEFAULT_ENVIRONMENT_ID);
        let mut tests = Self::default();
        for symbol in analysis.all_defined_symbols {
            if symbol.kind == DefinedSymbolKind::Test {
                tests.named.entry(symbol.name).or_insert_with(|| Written {
                    line: index.line_at(symbol.full_span.start()) + 1,
                    description: symbol.detail,
                });
            }
        }
        for case in &analysis.test_cases {
            let Some(name) = case.words.first().filter(|name| name.value.is_none()) else {
                continue;
            };
            let word = &source[name.span.start() as usize..name.span.end() as usize];
            if let Some(pattern) = NamePattern::of(word) {
                let description = case.words.get(1).and_then(|word| word.value.clone());
                let line = index.line_at(case.span.start()) + 1;
                tests
                    .computed
                    .push((pattern, Written { line, description }));
            }
        }
        tests
    }

    /// The test that ran as `name`. A computed name counts when no other test
    /// could have made it.
    pub fn get(&self, name: &str) -> Option<&Written> {
        self.named.get(name).or_else(|| {
            let mut fitting = self
                .computed
                .iter()
                .filter(|(pattern, _)| pattern.fits(name));
            let (_, written) = fitting.next()?;
            fitting.next().is_none().then_some(written)
        })
    }
}

/// The constant parts of a computed name: anything can stand between two.
#[derive(Debug)]
struct NamePattern(Vec<String>);

impl NamePattern {
    /// `None` for a name that doesn't start with a constant part: such a word
    /// fits the tests of other files as well.
    fn of(word: &str) -> Option<Self> {
        let quoted = word
            .strip_prefix('"')
            .and_then(|word| word.strip_suffix('"'));
        let lexer = Lexer::with_config(
            quoted.unwrap_or(word),
            LexerConfig::from_grammar(resolve_environment(DEFAULT_ENVIRONMENT_ID).grammar()),
        );
        let lexer = if quoted.is_some() {
            lexer.as_quoted_body()
        } else {
            lexer
        };
        let mut parts = vec![String::new()];
        let text = quoted.unwrap_or(word);
        for token in lexer.tokenise_all().ok()? {
            match token.kind {
                TokenType::Esc => {
                    let written = &text[token.span.start() as usize..token.span.end() as usize];
                    if written.contains('\\') {
                        return None;
                    }
                    parts.last_mut()?.push_str(written);
                }
                TokenType::Var | TokenType::Cmd => parts.push(String::new()),
                TokenType::Eol | TokenType::Eof => {}
                _ => return None,
            }
        }
        (parts.len() > 1 && !parts[0].is_empty()).then_some(Self(parts))
    }

    fn fits(&self, name: &str) -> bool {
        let [first, between @ .., last] = self.0.as_slice() else {
            return false;
        };
        let Some(mut rest) = name
            .strip_prefix(first.as_str())
            .and_then(|rest| rest.strip_suffix(last.as_str()))
        else {
            return false;
        };
        for part in between {
            let Some(at) = rest.find(part.as_str()) else {
                return false;
            };
            rest = &rest[at + part.len()..];
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{NamePattern, WrittenTests};

    fn fits(word: &str, name: &str) -> bool {
        NamePattern::of(word).is_some_and(|pattern| pattern.fits(name))
    }

    #[test]
    fn a_computed_name_fits_what_it_can_become() {
        assert!(fits("a-1.$x", "a-1.no"));
        assert!(fits("\"a-$x [f 1] b\"", "a-2 3 b"));
        assert!(fits("a-${x}.$y(1)-z", "a-1.2-z"));
        assert!(!fits("a-$x-z", "a-1"));
        assert!(!fits("aba$x-aba", "aba"));
        assert!(!fits("a-$x.$y.$z", "a-1.2"));
        assert!(!fits("$x-1", "a-1"));
    }

    #[test]
    fn a_line_is_known_when_one_test_fits() {
        let tests = WrittenTests::of(concat!(
            "package require tcltest\nnamespace import ::tcltest::*\n",
            "foreach i {1 2} {\n    test a-$i {computed} {set i} $i\n",
            "    test b-$i {} {set i} $i\n    test b-$i {} {set i} $i\n}\n",
            "test a-3 {written} {set i} 2\n",
        ));
        let line = |name| tests.get(name).map(|test| test.line);
        assert_eq!(line("a-1"), Some(4));
        assert_eq!(line("a-3"), Some(8));
        assert_eq!(line("b-1"), None);
        assert_eq!(line("c-1"), None);
        let description = tests.get("a-2").and_then(|test| test.description.clone());
        assert_eq!(description.as_deref(), Some("computed"));
    }
}
