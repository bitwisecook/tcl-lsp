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

//! Places that name a test, a constraint or a match mode outside the words
//! the analyser records: the array behind the constraints, the settings of the
//! test package, a name that is computed. A rename does not change them, so it
//! has to know that there are none.
//!
//! The text is read as text. That also finds a command line such as
//! `exec tclsh all.tcl -constraints net`, and it may stop a rename that would
//! have been right, never the other way round.

use tcl_compiler::analyser::TestNameUse;
use tcl_lexer::Span;
use tcl_registry::test_call::{TestCallSpec, TestPart};
use tcl_registry::{CommandRegistry, DefinedSymbolKind};

/// One file of the workspace, for [`place_left_behind`].
#[derive(Clone, Copy)]
pub struct FileText<'a> {
    /// Its text.
    pub text: &'a str,
    /// The names recorded in it.
    pub names: &'a [&'a TestNameUse],
    /// Whether it is the file of the rename or linked to it by `source`.
    pub linked: bool,
}

/// Why the rename of `target` can't be done because of `file`: a place in it
/// that names `target`, and that no edit changes.
#[must_use]
pub fn place_left_behind(
    registry: &CommandRegistry,
    target: &TestNameUse,
    new_name: &str,
    file: FileText<'_>,
) -> Option<(String, Span)> {
    let (at, len) = super::test_specs(registry).find_map(|(spec, call)| {
        let search = Search {
            registry,
            command: spec.name.rsplit("::").next().unwrap_or(spec.name),
            call,
            target,
            file,
        };
        search.find(new_name)
    })?;
    let span = Span::new(u32::try_from(at).ok()?, u32::try_from(at + len).ok()?);
    let line = file.text[..at].matches('\n').count() + 1;
    let reason = format!(
        "cannot rename `{}`: line {line} may name this {} too, and a rename does not change it \
         there: `{}`.",
        target.name,
        super::noun(target.kind),
        super::line_of(file.text, span),
    );
    Some((reason, span))
}

struct Search<'a> {
    registry: &'a CommandRegistry,
    /// The test command, without its namespace.
    command: &'a str,
    call: TestCallSpec,
    target: &'a TestNameUse,
    file: FileText<'a>,
}

impl Search<'_> {
    /// Where the place is, and its length.
    fn find(&self, new_name: &str) -> Option<(usize, usize)> {
        let old = self.target.name.as_str();
        match self.target.kind {
            DefinedSymbolKind::Test => self.name_filter(new_name),
            DefinedSymbolKind::Matcher if self.file.linked => self
                .option_value(TestPart::Match, old)
                .or_else(|| self.beside_a_computed_name(TestPart::Match, old)),
            DefinedSymbolKind::Constraint if self.file.linked => self
                .array_element(old)
                .or_else(|| self.option_value(TestPart::Constraints, old))
                .or_else(|| self.positional_value(TestPart::Constraints, old))
                .or_else(|| self.beside_a_computed_name(TestPart::Constraints, old)),
            // Another program's constraint of the same name is its own. One that
            // has none may still run the tests of this one with it.
            DefinedSymbolKind::Constraint if !self.defines_it() => self
                .option_value(TestPart::Constraints, old)
                .or_else(|| self.positional_value(TestPart::Constraints, old)),
            _ => None,
        }
    }

    fn defines_it(&self) -> bool {
        self.file
            .names
            .iter()
            .any(|name| name.defines && super::same_name(self.target, name))
    }

    /// `testConstraints(net)`, and `array set testConstraints {net 1}`.
    fn array_element(&self, old: &str) -> Option<(usize, usize)> {
        let array = self.call.constraint_array;
        self.words(array).find_map(|at| {
            let rest = &self.file.text[at + array.len()..];
            if let Some(index) = rest.strip_prefix('(') {
                let index = &index[..index.find(')')?];
                return (index == old && !self.is_recorded(at + array.len() + 1, index.len()))
                    .then_some((at, array.len() + index.len() + 2));
            }
            let value = value_after(self.file.text, at + array.len())?;
            has_word(value.1, old).then_some((at, array.len()))
        })
    }

    /// The value of a test's option in a command that is not a known test:
    /// `configure -constraints net`.
    fn option_value(&self, part: TestPart, old: &str) -> Option<(usize, usize)> {
        let options = self.call.options.iter().filter(|(_, of)| *of == part);
        options.into_iter().find_map(|(option, _)| {
            self.words(option).find_map(|at| {
                let (start, value) = value_after(self.file.text, at + option.len())?;
                (!self.is_recorded(start, value.len()) && has_word(value, old))
                    .then_some((at, option.len()))
            })
        })
    }

    /// The constraints of a test without options that the analyser has not
    /// read as one: `puts [test a-1 {} net {…} 1]`.
    fn positional_value(&self, part: TestPart, old: &str) -> Option<(usize, usize)> {
        self.positional_values(part)
            .find(|&(start, value)| !self.is_recorded(start, value.len()) && has_word(value, old))
            .map(|(start, value)| (start, value.len()))
    }

    /// The word of `part` in each call without options, and where it starts.
    fn positional_values(&self, part: TestPart) -> impl Iterator<Item = (usize, &str)> {
        self.words(self.command).filter_map(move |at| {
            let words = words_after(self.file.text, at + self.command.len());
            let tail = words.get(self.call.first_part..)?;
            if tail.first()?.1.starts_with('-') {
                return None;
            }
            let layouts = self.call.positional.iter();
            let layout = layouts.copied().find(|parts| parts.len() == tail.len())?;
            let index = layout.iter().position(|&of| of == part)?;
            tail.get(index).copied()
        })
    }

    /// `configure -skip {io-*}` where it takes the test under one of the names
    /// only. For `configure -skip $names`, any word of the file can be such a
    /// pattern.
    fn name_filter(&self, new_name: &str) -> Option<(usize, usize)> {
        let old = self.target.name.as_str();
        let tells_apart = |pattern: &str| {
            let takes = |name| tcl_syntax::glob::string_match(pattern, name);
            takes(old) != takes(new_name)
        };
        self.call.name_filters.iter().find_map(|filter| {
            self.words(filter).find_map(|at| {
                let (start, value) = value_after(self.file.text, at + filter.len())?;
                if self.is_recorded(start, value.len()) {
                    return None;
                }
                if value.contains(['$', '[']) {
                    return self.pattern_elsewhere(tells_apart);
                }
                (value.split_whitespace().any(tells_apart)).then_some((at, filter.len()))
            })
        })
    }

    /// A word that `is_pattern` accepts and that no edit changes.
    fn pattern_elsewhere(&self, is_pattern: impl Fn(&str) -> bool) -> Option<(usize, usize)> {
        let text = self.file.text;
        let ends = |c: char| c.is_whitespace() || "\"{}[];".contains(c);
        let mut from = 0;
        text.split(ends).find_map(|word| {
            let at = from;
            // Every character that ends a word is one byte long, or white space.
            from += word.len()
                + text[at + word.len()..]
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8);
            let line = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
            (!word.is_empty()
                && is_pattern(word)
                && !self.is_recorded(at, word.len())
                && !text[line..].trim_start().starts_with('#'))
            .then_some((at, word.len()))
        })
    }

    /// In a file that computes a name (`testConstraint $c 1`), a word that is
    /// the old name and that no edit changes, as in `foreach c {net web}`.
    fn beside_a_computed_name(&self, part: TestPart, old: &str) -> Option<(usize, usize)> {
        let options = self.call.options.iter();
        let option = options
            .filter(|(_, of)| *of == part)
            .map(|&(option, _)| option);
        let array = (part == TestPart::Constraints).then_some(self.call.constraint_array);
        let commands = self.registry.command_names().filter_map(|name| {
            let symbol = self.registry.get(name)?.defines_symbol?;
            (symbol.kind == self.target.kind).then(|| name.rsplit("::").next().unwrap_or(name))
        });
        let computed = option.chain(array).chain(commands).any(|word| {
            self.words(word)
                .any(|at| self.takes_computed(at + word.len()))
        });
        let computed = computed
            || self
                .positional_values(part)
                .any(|(_, value)| value.contains(['$', '[']));
        computed
            .then(|| self.words(old).find(|&at| !self.is_recorded(at, old.len())))?
            .map(|at| (at, old.len()))
    }

    /// Whether a `$` or a `[` is in the index or the word that follows.
    fn takes_computed(&self, at: usize) -> bool {
        let rest = &self.file.text[at..];
        let value = match rest.strip_prefix('(') {
            Some(index) => index.split(')').next(),
            None => value_after(self.file.text, at).map(|(_, value)| value),
        };
        value.is_some_and(|value| value.contains(['$', '[']))
    }

    fn is_recorded(&self, at: usize, len: usize) -> bool {
        self.file.names.iter().any(|name| {
            let (start, end) = (name.span.start() as usize, name.span.end() as usize);
            start < at + len && at < end
        })
    }

    /// Where `word` stands as a word of its own, outside comment lines.
    fn words<'t>(&'t self, word: &'t str) -> impl Iterator<Item = usize> + 't {
        let text = self.file.text;
        text.match_indices(word)
            .map(|(at, _)| at)
            .filter(move |&at| is_whole(text, at, word.len()))
            .filter(move |&at| {
                let line = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
                !text[line..].trim_start().starts_with('#')
            })
    }
}

fn is_whole(text: &str, at: usize, len: usize) -> bool {
    let inside = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
    !text[..at].ends_with(inside) && !text[at + len..].starts_with(inside)
}

fn has_word(value: &str, word: &str) -> bool {
    value
        .match_indices(word)
        .any(|(at, _)| is_whole(value, at, word.len()))
}

/// The word after `at`, and where it starts; without its braces or quotes.
fn value_after(text: &str, at: usize) -> Option<(usize, &str)> {
    let rest = &text[at..];
    let gap = rest.len() - rest.trim_start_matches([' ', '\t', '\\', '\r', '\n']).len();
    // Without a space it is part of a longer word, and a plain line end ends
    // the command.
    if gap == 0
        || rest[..gap]
            .trim_start_matches([' ', '\t'])
            .starts_with('\n')
    {
        return None;
    }
    let start = at + gap;
    let word = &text[start..];
    let close = match word.as_bytes().first()? {
        b'{' => matching(word, '{', '}'),
        b'[' => return Some((start, &word[..matching(word, '[', ']')])),
        b'"' => word[1..].find('"').map_or(word.len(), |end| end + 1),
        _ => {
            let mut depth = 0_usize;
            let end = word.find(|c: char| {
                let ends = depth == 0 && " \t\n\r;]}\"".contains(c);
                match c {
                    '[' => depth += 1,
                    ']' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                ends
            });
            return Some((start, &word[..end.unwrap_or(word.len())]));
        }
    };
    Some((start + 1, &word[1..close]))
}

/// The words of the command after `at`, without their braces or quotes, and
/// where each starts.
fn words_after(text: &str, mut at: usize) -> Vec<(usize, &str)> {
    let mut words = Vec::new();
    while let Some((start, word)) = value_after(text, at) {
        let end = start + word.len();
        let enclosed = text[..start].ends_with(['{', '"']);
        if word.is_empty() && !enclosed {
            break;
        }
        words.push((start, word));
        let closed = enclosed || word.starts_with('[');
        at = end + usize::from(closed && end < text.len());
    }
    words
}

/// Where the bracket that `word` starts with closes, or its end.
fn matching(word: &str, open: char, close: char) -> usize {
    let mut depth = 0_usize;
    for (at, c) in word.char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return at;
            }
        }
    }
    word.len()
}
