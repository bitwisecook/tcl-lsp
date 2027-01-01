// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker and contributors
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

//! The lines that [`super`] aligns: commands, continued lines, braced lists.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use tcl_lexer::LexerConfig;
use tcl_registry::{CommandRegistry, IntrinsicId};
use tcl_syntax::list::{find_element, is_list_space, split_list_raw};

use super::{Cell, Content, Finder, Heading, Mark, Row, Spot, State, Table, column_after};
use crate::formatting::config::{Alignment, FormatterConfig, IndentStyle};
use crate::formatting::script_layout::{Separator, same_words, separators};

/// A cell of a line, before its text is copied.
struct Cut {
    text: Range<usize>,
    /// The separator before it.
    separator: Option<usize>,
    after: usize,
    depth: u32,
}

/// The cells of `text`, whose words stand in `outer` brackets, `end` of them
/// still open behind it. With `registry`, the words of a `[list …]` are cells
/// too: that is one value as a whole, and a table often has one in each row.
fn cut(
    text: &str,
    separators: &[Separator],
    (outer, end): (u32, u32),
    registry: Option<&CommandRegistry>,
) -> Vec<Cut> {
    let mut cuts = Vec::new();
    let (mut start, mut before_it, mut depth) = (0, None, outer);
    let closings = |chunk: &str, count: u32| {
        let count = count as usize;
        let closed = chunk.len() - chunk.trim_end_matches(']').len() >= count;
        if closed && count < chunk.len() {
            count
        } else {
            0
        }
    };
    for (index, separator) in separators.iter().enumerate() {
        if separator.depth < outer {
            break;
        }
        let chunk = &text[start..separator.span.start];
        let after = if separator.depth <= depth {
            closings(chunk, depth - separator.depth)
        } else if separator.depth == depth + 1
            && let Some(name) = chunk.strip_prefix('[')
            && registry.is_some_and(|registry| makes_a_list(name, registry))
            && closes_within(separators, index, text)
        {
            0
        } else {
            continue;
        };
        cuts.push(Cut {
            text: start..separator.span.start,
            separator: before_it,
            after,
            depth: before_it.map_or(outer, |at: usize| separators[at].depth),
        });
        (start, before_it, depth) = (separator.span.end, Some(index), separator.depth);
    }
    let chunk = &text[start..];
    cuts.push(Cut {
        text: start..text.len(),
        separator: before_it,
        after: closings(chunk, depth.saturating_sub(end)),
        depth: before_it.map_or(outer, |at| separators[at].depth),
    });
    cuts
}

fn makes_a_list(name: &str, registry: &CommandRegistry) -> bool {
    registry
        .get(name)
        .is_some_and(|spec| spec.intrinsic_ids().contains(&IntrinsicId::ListConstruct))
}

/// Whether the brackets that `opening` stands in have only plain blanks at
/// their own level, and a word behind each.
fn closes_within(separators: &[Separator], opening: usize, text: &str) -> bool {
    let depth = separators[opening].depth;
    separators[opening..]
        .iter()
        .take_while(|separator| separator.depth >= depth)
        .filter(|separator| separator.depth == depth)
        .all(|separator| {
            text[separator.span.clone()]
                .bytes()
                .all(|byte| byte == b' ')
                && !text[separator.span.end..].starts_with(']')
        })
}

/// A line of text and the separators in it.
struct Line<'t> {
    text: &'t str,
    /// Where its words start.
    start: usize,
    /// Byte ranges in `text`.
    separators: Vec<Separator>,
}

impl Line<'_> {
    fn column(&self, at: usize) -> usize {
        column_after(0, &self.text[..at])
    }

    /// Where `cuts` stand in this line, its words starting at column `base`.
    fn spots(&self, cuts: &[Cut], base: usize) -> Vec<Spot> {
        let start = self.column(self.start);
        cuts.iter()
            .map(|cut| {
                let (gap, at) = cut.separator.map_or((0, start), |index| {
                    let span = &self.separators[index].span;
                    let end = self.column(span.end);
                    (end - self.column(span.start), end)
                });
                Spot {
                    at: (base + at).saturating_sub(start),
                    gap,
                }
            })
            .collect()
    }
}

/// A line that may become a row, as it is laid out and as it was written.
struct Draft<'t> {
    /// The laid out words, each separator as the engine leaves it.
    words: Line<'t>,
    written: Option<Line<'t>>,
    brackets: (u32, u32),
    open: String,
    base: usize,
    head: String,
    /// What goes behind the words, and the column and the gap it had.
    special: Option<(String, Content, Option<Spot>)>,
}

impl Draft<'_> {
    fn cut(&self, registry: Option<&CommandRegistry>) -> Vec<Cut> {
        cut(
            self.words.text,
            &self.words.separators,
            self.brackets,
            registry,
        )
    }

    /// The brackets of its cells, for the comparison with other rows.
    fn shape(&self, registry: &CommandRegistry) -> Vec<u32> {
        self.cut(Some(registry))
            .iter()
            .map(|cut| cut.depth - self.brackets.0)
            .collect()
    }

    fn row(self, registry: Option<&CommandRegistry>) -> (Row, Vec<Spot>) {
        let mut cuts = self.cut(registry);
        // No column is known behind a tab in a word, so nothing is lined up
        // there.
        let all = cuts.len() + usize::from(self.special.is_some());
        let tab = cuts
            .iter()
            .position(|cut| self.words.text[cut.text.clone()].contains('\t'));
        let unplaced = tab.is_some_and(|at| at + 1 < all);
        if unplaced {
            cuts = vec![Cut {
                text: 0..self.words.text.len(),
                separator: None,
                after: 0,
                depth: self.brackets.0,
            }];
        }
        let same_words = |line: &&Line<'_>| line.separators.len() == self.words.separators.len();
        let written = self.written.as_ref().filter(same_words);
        let mut spots = written.unwrap_or(&self.words).spots(&cuts, self.base);
        let mut cells: Vec<Cell> = cuts
            .iter()
            .map(|cut| {
                let text = &self.words.text[cut.text.clone()];
                Cell::new(text, cut.after, cut.depth > self.brackets.0)
            })
            .collect();
        if let Some((text, ..)) = self.special.as_ref().filter(|_| unplaced) {
            let whole = format!("{} {text}", self.words.text);
            cells = vec![Cell::new(&whole, 0, false)];
        } else if let Some((text, content, spot)) = self.special {
            let end = spots.last().zip(cells.last());
            let end = end.map_or(0, |(spot, cell)| spot.at + cell.core + cell.after);
            spots.push(spot.unwrap_or(Spot {
                at: end + 1,
                gap: 1,
            }));
            cells.push(Cell::special(&text, content));
        }
        let row = Row {
            open: self.open,
            base: self.base,
            cells,
            head: self.head,
        };
        (row, spots)
    }
}

/// The table of `drafts`. A `[list …]` is entered where the rows with one
/// head have the same brackets, as far as they go.
fn table(
    drafts: Vec<Draft<'_>>,
    headings: Vec<(Heading, Vec<Mark>)>,
    (indent, labels): (usize, usize),
    registry: &CommandRegistry,
) -> (Table, State) {
    let shapes: Vec<Vec<u32>> = drafts.iter().map(|draft| draft.shape(registry)).collect();
    let mut longest: HashMap<&str, &[u32]> = HashMap::new();
    for (draft, shape) in drafts.iter().zip(&shapes) {
        let most = longest.entry(&draft.head).or_default();
        if shape.len() > most.len() {
            *most = shape;
        }
    }
    let unlike: HashSet<String> = drafts
        .iter()
        .zip(&shapes)
        .filter(|(draft, shape)| !longest[&*draft.head].starts_with(shape))
        .map(|(draft, _)| draft.head.clone())
        .collect();
    let (rows, spots) = drafts
        .into_iter()
        .map(|draft| {
            let alike = !unlike.contains(&draft.head);
            draft.row(alike.then_some(registry))
        })
        .unzip();
    let (headings, marks) = headings.into_iter().unzip();
    (
        Table {
            rows,
            headings,
            indent,
            labels,
            continued: false,
        },
        State {
            rows: spots,
            headings: marks,
        },
    )
}

/// `words`, a command, with the delimiter that closes its last word. The
/// tokens of a word leave it out.
fn with_closing(source: &str, words: Range<usize>) -> Range<usize> {
    let rest = &source[words.end..];
    words.start..source.len() - rest.trim_start_matches(['"', '}', ']']).len()
}

/// Where a command stood in the source, with the comment behind it.
struct Written<'s> {
    /// From the start of its line to the end of it.
    line: &'s str,
    words: Range<usize>,
    hash: Option<usize>,
}

impl<'s> Written<'s> {
    /// `None` where `words` are not alone on one line of `source`.
    fn new(source: &'s str, words: Range<usize>, hash: Option<usize>) -> Option<Self> {
        let words = with_closing(source, words);
        let start = source[..words.start].rfind('\n').map_or(0, |at| at + 1);
        let end = source[words.end..]
            .find('\n')
            .map_or(source.len(), |at| words.end + at);
        let alone = source[start..words.start].trim().is_empty()
            && !source[words.clone()].contains('\n')
            && hash.is_none_or(|hash| (words.end..end).contains(&hash));
        alone.then(|| Self {
            line: &source[start..end],
            words: words.start - start..words.end - start,
            hash: hash.map(|hash| hash - start),
        })
    }

    fn line(&self, lexer: LexerConfig) -> Option<Line<'s>> {
        let text = &self.line[..self.words.end];
        let mut separators = separators(&text[self.words.start..], lexer)?;
        for separator in &mut separators {
            separator.span.start += self.words.start;
            separator.span.end += self.words.start;
        }
        Some(Line {
            text,
            start: self.words.start,
            separators,
        })
    }

    /// The place of the comment: people line up the `#`, and the `;` before
    /// it may stand further left.
    fn comment(&self) -> Option<Spot> {
        let column = |at: usize| column_after(0, &self.line[..at]);
        let at = column(self.hash?).saturating_sub(1);
        Some(Spot {
            at: at.saturating_sub(column(self.words.start)),
            gap: at.saturating_sub(column(self.words.end)),
        })
    }
}

/// A command or a comment that was laid out on one line.
enum Entry<'s> {
    Command {
        /// The bytes of the words in the laid out line.
        words: Range<usize>,
        written: Option<Written<'s>>,
    },
    Comment {
        /// The line of the source up to the end of the comment, and where
        /// the comment starts in it.
        written: (&'s str, usize),
    },
}

/// The neighbouring lines of a script that may share columns. Without an
/// alignment there never is one in it.
pub(in crate::formatting) struct Sheet<'s> {
    source: &'s str,
    indent: &'s str,
    registry: &'s CommandRegistry,
    entries: Vec<(usize, Entry<'s>)>,
}

impl<'s> Sheet<'s> {
    /// The lines of the script `source`, laid out behind `indent`.
    pub(in crate::formatting) const fn new(
        source: &'s str,
        indent: &'s str,
        registry: &'s CommandRegistry,
    ) -> Self {
        Self {
            source,
            indent,
            registry,
            entries: Vec::new(),
        }
    }

    pub(in crate::formatting) const fn indent(&self) -> &'s str {
        self.indent
    }

    /// A command joined the one on the last of `lines`, as in `a; b`. A line
    /// with several commands is no row.
    pub(in crate::formatting) fn joined(&mut self, lines: &mut [String], config: &FormatterConfig) {
        self.entries.pop_if(|entry| entry.0 + 1 == lines.len());
        self.flush(lines, config);
    }

    /// Take the last of `lines`, a command whose words end at byte `end` of
    /// it. They were at `words` in the source, with a comment at `hash`.
    pub(in crate::formatting) fn command(
        &mut self,
        lines: &mut [String],
        end: usize,
        (words, hash): (Range<usize>, Option<usize>),
        config: &FormatterConfig,
    ) {
        let Some(at) = self.last_line(lines, config) else {
            return;
        };
        let words_out = self.indent.len()..end;
        if lines[at].get(words_out.clone()).is_none() {
            self.flush(lines, config);
            return;
        }
        let written = Written::new(self.source, words, hash);
        self.entries.push((
            at,
            Entry::Command {
                words: words_out,
                written,
            },
        ));
    }

    /// Take the last of `lines`, which is `comment` of the source.
    pub(in crate::formatting) fn comment(
        &mut self,
        lines: &mut [String],
        comment: Range<usize>,
        config: &FormatterConfig,
    ) {
        let Some(at) = self.last_line(lines, config) else {
            return;
        };
        let start = self.source[..comment.start]
            .rfind('\n')
            .map_or(0, |at| at + 1);
        self.entries.push((
            at,
            Entry::Comment {
                written: (&self.source[start..comment.end], comment.start - start),
            },
        ));
    }

    /// The index of the last of `lines`. What takes several lines ends the
    /// table.
    fn last_line(&mut self, lines: &mut [String], config: &FormatterConfig) -> Option<usize> {
        if config.alignment == Alignment::Collapse {
            return None;
        }
        if lines.last()?.contains('\n') {
            self.flush(lines, config);
            return None;
        }
        Some(lines.len() - 1)
    }

    /// Whether there can be a column: somebody padded a word, a comment asks
    /// for columns, or the rows may be numbers.
    fn may_align(&self, lines: &[String], config: &FormatterConfig) -> bool {
        let mut rows = 0;
        let mut padded = false;
        let mut numbers = 0;
        for (at, entry) in &self.entries {
            let Entry::Command { words, written } = entry else {
                continue;
            };
            let text = &lines[*at][words.clone()];
            rows += 1;
            padded |= text.contains("  ");
            numbers += usize::from(
                text.trim_end_matches(']')
                    .ends_with(|last: char| last.is_ascii_hexdigit() || last == '.'),
            );
            padded |= written.as_ref().is_some_and(|written| {
                let text = &written.line[written.words.start..];
                text.contains("  ") || text.contains('\t')
            });
        }
        let least = config.alignment_number_rows;
        let headed = config.alignment_headings && rows < self.entries.len();
        rows >= if headed { 1 } else { 2 }
            && (padded
                || config.alignment == Alignment::Align
                    && (config.alignment_marked || least > 0 && numbers >= least))
    }

    /// Align the collected lines, and start again behind them.
    pub(in crate::formatting) fn flush(&mut self, lines: &mut [String], config: &FormatterConfig) {
        if self.entries.is_empty() {
            return;
        }
        let sheet = Self {
            entries: std::mem::take(&mut self.entries),
            ..*self
        };
        if !sheet.may_align(lines, config) {
            return;
        }
        let Some((rows, heads, table, state)) = sheet.table(lines, config) else {
            return;
        };
        let state = table.settle(state, config);
        for (row, at) in rows.into_iter().enumerate() {
            let text = table.row_text(row, &state);
            if text != lines[at] && same_words(&text, &lines[at], config.lexer_config()) {
                lines[at] = text;
            }
        }
        for ((heading, marks), at) in table.headings.iter().zip(&state.headings).zip(heads) {
            lines[at] = heading.text(marks);
        }
    }

    fn table(
        self,
        lines: &[String],
        config: &FormatterConfig,
    ) -> Option<(Vec<usize>, Vec<usize>, Table, State)> {
        let lexer = config.lexer_config();
        let left = column_after(0, self.indent);
        let (mut rows, mut heads) = (Vec::new(), Vec::new());
        let (mut drafts, mut headings) = (Vec::new(), Vec::new());
        let code = self.entries.iter().find_map(|(_, entry)| match entry {
            Entry::Command {
                written: Some(written),
                ..
            } => Some(column_after(0, &written.line[..written.words.start])),
            _ => None,
        });
        for (at, entry) in self.entries {
            let line = &lines[at];
            match entry {
                Entry::Command { words, written } => {
                    let text = &line[words.clone()];
                    let comment = line[words.end..].trim_start();
                    let separators = separators(text, lexer)?;
                    let head = text[..separators.first().map_or(text.len(), |one| one.span.start)]
                        .to_owned();
                    let spot = written.as_ref().and_then(Written::comment);
                    drafts.push(Draft {
                        words: Line {
                            text,
                            start: 0,
                            separators,
                        },
                        written: written.and_then(|written| written.line(lexer)),
                        brackets: (0, 0),
                        open: self.indent.to_owned(),
                        base: 0,
                        head,
                        special: (!comment.is_empty())
                            .then(|| (comment.to_owned(), Content::Comment, spot)),
                    });
                    rows.push(at);
                }
                Entry::Comment { written } => {
                    if config.alignment_headings
                        && let Some(heading) = heading(line, written, left, code.unwrap_or(left))
                    {
                        headings.push(heading);
                        heads.push(at);
                    }
                }
            }
        }
        let (table, state) = table(drafts, headings, (left, 2), self.registry);
        Some((rows, heads, table, state))
    }
}

/// The words of a comment line, and where they stood. The code stood at
/// column `code` and goes to column `indent`.
fn heading(
    line: &str,
    (written, start): (&str, usize),
    indent: usize,
    code: usize,
) -> Option<(Heading, Vec<Mark>)> {
    fn words(text: &str) -> Vec<(usize, &str)> {
        text.split([' ', '\t'])
            .filter(|word| !word.is_empty())
            .map(|word| (word.as_ptr().addr() - text.as_ptr().addr(), word))
            .collect()
    }
    fn marks(text: &str, words: &[(usize, &str)], code: usize) -> Vec<Mark> {
        let mut end = None;
        words
            .iter()
            .map(|&(at, word)| {
                let column = column_after(0, &text[..at]);
                let before = end.replace(column_after(0, &text[..at + word.len()]));
                Mark {
                    at: column.checked_sub(code),
                    gap: before.map_or(0, |before| column - before),
                }
            })
            .collect()
    }
    let found = words(line);
    let open = line[..found.first()?.0].to_owned();
    let heading = Heading {
        open,
        words: found.iter().map(|(_, word)| (*word).to_owned()).collect(),
    };
    let own = marks(line, &found, indent);
    // A tab, or a blank at the end, is part of the comment.
    if heading.text(&own) != line {
        return None;
    }
    let source = words(written);
    let same = source.len() == found.len() && source.first()?.0 == start;
    let marks = if same {
        marks(written, &source, code)
    } else {
        own
    };
    Some((heading, marks))
}

/// A command with its `\`-newlines kept, where the lines they make are a
/// table. `line` is the whole command laid out on one line, behind `indent`.
pub(in crate::formatting) fn keep_continuations(
    source: &str,
    words: Range<usize>,
    line: &str,
    indent: &str,
    config: &FormatterConfig,
    registry: &CommandRegistry,
) -> Option<String> {
    let words = with_closing(source, words);
    if !source[words.clone()].contains("\\\n") || line.contains('\n') {
        return None;
    }
    let line_start = source[..words.start].rfind('\n').map_or(0, |at| at + 1);
    if !source[line_start..words.start].trim().is_empty() {
        return None;
    }
    let lexer = config.lexer_config();
    let laid_out = &line[indent.len()..];
    let written = separators(&source[words.clone()], lexer)?;
    let separators = separators(laid_out, lexer)?;
    if written.len() != separators.len() {
        return None;
    }
    let left = column_after(0, &source[line_start..words.start]);
    let drafts = continued_drafts(
        (
            &source[line_start..words.end],
            words.start - line_start,
            &written,
        ),
        (laid_out, &separators),
        left,
    )?;
    let (mut table, mut state) = table(
        number_runs(drafts),
        Vec::new(),
        (column_after(0, indent), 1),
        registry,
    );
    table.continued = true;
    share_indentation(&mut table, &mut state, indent, config);
    let state = super::repeat(&table, state, config)?;
    if !table.lines_up(&state, config) {
        return None;
    }
    let lines: Vec<String> = (0..table.rows.len())
        .map(|row| table.row_text(row, &state))
        .collect();
    let fits = |line: &String| line.len() <= config.max_line_length;
    let text = lines.join("\n");
    (lines.iter().all(fits) && same_words(&text, line, lexer)).then_some(text)
}

/// A draft for each line of a continued command. `None` where one stands left
/// of the command, or holds no word.
fn continued_drafts<'t>(
    (source, start, written): (&'t str, usize, &[Separator]),
    (laid_out, separators): (&'t str, &[Separator]),
    left: usize,
) -> Option<Vec<Draft<'t>>> {
    let mut drafts = Vec::new();
    let (mut first, mut depth) = (0, 0);
    let (mut from, mut from_written) = (0, start);
    for at in 0..=separators.len() {
        let breaks = written.get(at).map(|one| {
            let span = start + one.span.start..start + one.span.end;
            let backslash = source[span.clone()].find("\\\n");
            (span, backslash)
        });
        if matches!(breaks, Some((_, None))) {
            continue;
        }
        let (to, end_depth) = separators
            .get(at)
            .map_or((laid_out.len(), 0), |one| (one.span.start, one.depth));
        let to_written = breaks.as_ref().map_or(source.len(), |(span, _)| span.start);
        let line_start = source[..from_written].rfind('\n').map_or(0, |at| at + 1);
        let text = &source[line_start..to_written];
        let moved = |one: &Separator, by: usize, back: usize| Separator {
            span: one.span.start + by - back..one.span.end + by - back,
            depth: one.depth,
        };
        let base = column_after(0, &source[line_start..from_written]).checked_sub(left)?;
        if from == to || text.contains('\n') {
            return None;
        }
        let word_start = from_written;
        let special = breaks.map(|(span, backslash)| {
            let before = column_after(0, &source[line_start..span.start]);
            let at = span.start + backslash.unwrap_or_default();
            let at = column_after(0, &source[line_start..at]);
            let spot = Spot {
                at: at.saturating_sub(left),
                gap: at - before,
            };
            from_written = span.end;
            ("\\".to_owned(), Content::Backslash, Some(spot))
        });
        drafts.push(Draft {
            words: Line {
                text: &laid_out[from..to],
                start: 0,
                separators: separators[first..at]
                    .iter()
                    .map(|one| moved(one, 0, from))
                    .collect(),
            },
            written: Some(Line {
                text,
                start: word_start - line_start,
                separators: written[first..at]
                    .iter()
                    .map(|one| moved(one, start, line_start))
                    .collect(),
            }),
            brackets: (depth, end_depth),
            open: String::new(),
            base,
            head: String::new(),
            special,
        });
        from = separators.get(at).map_or(to, |one| one.span.end);
        (first, depth) = (at + 1, end_depth);
    }
    Some(drafts)
}

/// Give the lines that may share columns one head: neighbours in the same
/// brackets with the same indentation. Numbers may be padded on the left.
fn number_runs(mut drafts: Vec<Draft<'_>>) -> Vec<Draft<'_>> {
    let is_number = |draft: &Draft<'_>| {
        let word = draft.words.separators.first();
        let text = &draft.words.text[..word.map_or(draft.words.text.len(), |one| one.span.start)];
        Content::of(text.trim_end_matches(']')).is_number()
    };
    let closes = |draft: &Draft<'_>| draft.words.text.bytes().all(|byte| byte == b']');
    let mut run = 0;
    for at in 1..drafts.len() {
        let (before, here) = (&drafts[at - 1], &drafts[at]);
        let together = at > 1
            && before.brackets.0 == here.brackets.0
            && !closes(here)
            && (before.base == here.base || is_number(before) && is_number(here));
        run += usize::from(!together);
        drafts[at].head = run.to_string();
    }
    drafts
}

/// The lines of a run start where the leftmost of them does. What the others
/// have more is padding.
fn share_indentation(table: &mut Table, state: &mut State, indent: &str, config: &FormatterConfig) {
    let tab = super::TAB_STOP;
    let tabs =
        config.indent_style == IndentStyle::Tabs && column_after(0, indent).is_multiple_of(tab);
    for run in table
        .rows
        .iter_mut()
        .zip(&mut state.rows)
        .collect::<Vec<_>>()
        .chunk_by_mut(|left, right| left.0.head == right.0.head)
    {
        let least = run
            .iter()
            .map(|(row, _)| row.base)
            .min()
            .unwrap_or_default();
        for (row, spots) in run {
            spots[0].gap = row.base - least;
            row.base = least;
            let blanks = if tabs && least.is_multiple_of(tab) {
                "\t".repeat(least / tab)
            } else {
                " ".repeat(least)
            };
            row.open = format!("{indent}{blanks}");
        }
    }
}

impl Table {
    /// Whether the lines of a command are a table: they have a column, or
    /// all words of a run stand under each other.
    fn lines_up(&self, state: &State, config: &FormatterConfig) -> bool {
        let finder = Finder::new(self, state, config);
        let plain = |place: &super::Place| !self.rows[place.0].cells[place.1].content.is_special();
        let columns = match config.alignment {
            Alignment::Collapse => return false,
            Alignment::Preserve => finder.standing_columns(),
            Alignment::Align => finder.columns(),
        };
        let starts = |row: usize| {
            let cells = self.rows[row].cells.iter().zip(&state.rows[row]);
            cells
                .filter(|(cell, _)| !cell.content.is_special())
                .map(|(_, spot)| spot.at)
                .collect::<Vec<_>>()
        };
        columns
            .iter()
            .any(|column| column.found && column.cells.iter().all(plain))
            || finder.runs.iter().filter(|run| run.len() > 1).any(|run| {
                let first = starts(run[0]);
                first.len() > 1 && run.iter().all(|&row| starts(row) == first)
            })
    }
}

/// The elements of `text`, delimiters included. `None` where it is no list.
fn elements(text: &str) -> Option<Vec<Range<usize>>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(element) = find_element(text, from).ok()? {
        let blanks = text.as_bytes()[from..]
            .iter()
            .take_while(|&&byte| is_list_space(byte));
        let start = from + blanks.count();
        let end = text[..element.next].trim_end_matches(|one: char| one.is_ascii_whitespace());
        out.push(start..end.len());
        from = element.next;
    }
    Some(out)
}

/// A line of a braced list as a row. One braced element alone is a row of
/// its own elements.
fn list_row(line: &str) -> Option<(Row, Vec<Spot>)> {
    let mut words = elements(line)?;
    let start = words.first()?.start;
    if line.trim_end().ends_with('\\') || line[start..].starts_with('#') {
        return None;
    }
    let (mut open, mut close) = (start, line.trim_end().len());
    if let [one] = &words[..]
        && line[one.clone()].starts_with('{')
        && let Some(inner) = elements(&line[one.start + 1..one.end - 1])
        && inner.len() > 1
    {
        let moved = |word: Range<usize>| one.start + 1 + word.start..one.start + 1 + word.end;
        (open, close) = (one.start + 1, one.end);
        words = inner.into_iter().map(moved).collect();
    }
    let last = words.len() - 1;
    let base = column_after(0, &line[..open]);
    let mut end = base;
    let (cells, spots) = words
        .iter()
        .enumerate()
        .map(|(at, word)| {
            let to = if at == last { close } else { word.end };
            let start = column_after(0, &line[..word.start]);
            let gap = start - end;
            end = column_after(0, &line[..word.end]);
            let cell = Cell::new(&line[word.start..to], to - word.end, false);
            (cell, Spot { at: start, gap })
        })
        .unzip::<_, _, Vec<_>, Vec<_>>();
    if cells.iter().any(|cell| cell.text.contains('\t')) {
        return None;
    }
    let row = Row {
        open: line[..open].to_owned(),
        base,
        cells,
        head: base.to_string(),
    };
    Some((row, spots))
}

/// The list `text`, the inside of a braced word, with the elements of its
/// lines in columns. `None` where there is nothing to change.
pub(in crate::formatting) fn align_braced(text: &str, config: &FormatterConfig) -> Option<String> {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let mut rows: Vec<(usize, (Row, Vec<Spot>))> = Vec::new();
    for at in 0..=lines.len() {
        // The braces around the list share its first and its last line.
        let inside = at > 0 && at + 1 < lines.len();
        if let Some(row) = lines
            .get(at)
            .filter(|_| inside)
            .and_then(|line| list_row(line))
        {
            rows.push((at, row));
            continue;
        }
        let (places, run): (Vec<usize>, Vec<_>) = std::mem::take(&mut rows).into_iter().unzip();
        let (run, spots) = run.into_iter().unzip();
        let table = Table {
            rows: run,
            headings: Vec::new(),
            indent: 0,
            labels: 1,
            continued: false,
        };
        let state = State {
            rows: spots,
            headings: Vec::new(),
        };
        // What isn't a table stays as it was written.
        if places.len() < 2 || Finder::new(&table, &state, config).columns().is_empty() {
            continue;
        }
        let state = table.settle(state, config);
        for (row, place) in places.into_iter().enumerate() {
            lines[place] = table.row_text(row, &state);
        }
    }
    let aligned = lines.join("\n");
    (aligned != text && same_lists(text, &aligned)).then_some(aligned)
}

/// Whether the elements of both lists are the same, or are themselves the
/// same lists.
fn same_lists(left: &str, right: &str) -> bool {
    let (Ok(left), Ok(right)) = (split_list_raw(left), split_list_raw(right)) else {
        return false;
    };
    left.len() == right.len()
        && left.iter().zip(&right).all(|(left, right)| {
            left == right
                || matches!(
                    (split_list_raw(left), split_list_raw(right)),
                    (Ok(left), Ok(right)) if left == right
                )
        })
}
