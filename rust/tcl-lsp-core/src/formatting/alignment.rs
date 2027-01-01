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

//! Columns of neighbouring lines.
//!
//! A [`Table`] is a run of lines cut into cells at blanks that only separate
//! words. Its [`State`] says where each cell stands. A [`Finder`] looks for the
//! columns the author meant and a [`Placer`] gives every cell its place, over
//! and over until nothing moves, so that the finished text gives the same text
//! again. Nothing here changes anything but blanks.

use std::collections::{BTreeMap, BTreeSet};

use unicode_width::UnicodeWidthStr;

use super::config::{Alignment, FormatterConfig, NumberAlignment};

mod rows;
#[cfg(test)]
mod tests;

pub(super) use rows::{Sheet, align_braced, keep_continuations};

/// A tab in the source reaches to the next multiple of this.
const TAB_STOP: usize = 8;

/// A table that hasn't settled after this many rounds is laid out again from
/// single blanks, and stays like that if it doesn't settle then either.
const MAX_ROUNDS: usize = 8;

/// The columns `text` takes on a screen: none for a combining character, two
/// for a wide one.
fn width(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.width()
    }
}

/// The column behind `text` when it starts at column `from`.
fn column_after(from: usize, text: &str) -> usize {
    let mut parts = text.split('\t');
    let first = from + parts.next().map_or(0, width);
    parts.fold(first, |at, part| {
        (at / TAB_STOP + 1) * TAB_STOP + width(part)
    })
}

/// What a cell holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Content {
    Word,
    /// The sign's width, and the width up to the decimal point.
    Number(usize, usize),
    /// The comment behind a command.
    Comment,
    /// The backslash at the end of a continued line.
    Backslash,
}

impl Content {
    fn of(text: &str) -> Self {
        number(text).map_or(Self::Word, |(sign, point)| Self::Number(sign, point))
    }

    const fn is_number(self) -> bool {
        matches!(self, Self::Number(..))
    }

    const fn is_special(self) -> bool {
        matches!(self, Self::Comment | Self::Backslash)
    }
}

/// The widths of the sign and of what stands before the decimal point, when
/// `text` is a number, with or without commas around it.
fn number(text: &str) -> Option<(usize, usize)> {
    let text = text.trim_end_matches(',');
    let bare = text.strip_prefix(['-', '+']).unwrap_or(text);
    let sign = text.len() - bare.len();
    // number-drift-ok: only the look counts here, for where blanks go
    if let Some(hex) = bare.strip_prefix("0x").or_else(|| bare.strip_prefix("0X")) {
        let digits = !hex.is_empty() && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
        return digits.then_some((sign, text.len()));
    }
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let whole = digits(bare);
    let mut rest = &bare[whole..];
    let mut fraction = 0;
    if let Some(behind) = rest.strip_prefix('.') {
        fraction = digits(behind);
        rest = &behind[fraction..];
    }
    if whole + fraction == 0 {
        return None;
    }
    if let Some(exponent) = rest.strip_prefix(['e', 'E']) {
        let exponent = exponent.strip_prefix(['-', '+']).unwrap_or(exponent);
        rest = if exponent.is_empty() {
            return None;
        } else {
            &exponent[digits(exponent)..]
        };
    }
    rest.is_empty().then_some((sign, sign + whole))
}

/// The text between two separators of a line.
#[derive(Debug, Clone)]
struct Cell {
    text: String,
    /// The closing brackets behind the part that is lined up.
    after: usize,
    /// The width of that part.
    core: usize,
    content: Content,
    /// It stands in a `[list …]` that the line's own columns run through.
    inner: bool,
}

impl Cell {
    fn new(text: &str, after: usize, inner: bool) -> Self {
        let core = &text[..text.len() - after];
        Self {
            text: text.to_owned(),
            after,
            core: width(core),
            content: Content::of(core),
            inner,
        }
    }

    /// Whether it looks like the name of an option, such as `-width`.
    fn names_option(&self) -> bool {
        let mut core = self.text.bytes();
        core.next() == Some(b'-') && core.next().is_some_and(|byte| byte.is_ascii_alphabetic())
    }

    fn special(text: &str, content: Content) -> Self {
        Self {
            content,
            ..Self::new(text, 0, false)
        }
    }

    /// How far the point that `edge` lines up is from the start of the core.
    fn edge(&self, edge: Edge) -> usize {
        match (edge, self.content) {
            (Edge::Digits, Content::Number(sign, _)) => sign,
            (Edge::Point, Content::Number(_, point)) => point,
            (Edge::Point | Edge::End, _) => self.core,
            (Edge::Start | Edge::Digits, _) => 0,
        }
    }
}

/// The point of its cells that a column lines up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Edge {
    Start,
    /// The first digit, behind a sign.
    Digits,
    End,
    Point,
}

/// A line of a table.
#[derive(Debug, Clone)]
struct Row {
    /// What stands before the first cell.
    open: String,
    /// The column of the first cell, when nothing pads it.
    base: usize,
    cells: Vec<Cell>,
    /// Rows next to each other with the same head have the same columns.
    head: String,
}

impl Row {
    /// Whether the cell at `at` is an option with a value behind it.
    fn is_option(&self, at: usize) -> bool {
        self.cells[at].names_option()
            && self
                .cells
                .get(at + 1)
                .is_some_and(|next| !next.content.is_special())
    }

    /// Where the first option stands.
    fn first_option(&self) -> Option<usize> {
        (1..self.cells.len()).find(|&at| self.is_option(at))
    }

    /// The bytes of the line without its padding, and those of the cells that
    /// may go over the limit.
    fn bytes(&self) -> (usize, usize) {
        let special = self.cells.iter().filter(|cell| cell.content.is_special());
        (
            self.open.len() + self.cells.iter().map(|cell| cell.text.len()).sum::<usize>(),
            special.map(|cell| cell.text.len()).sum(),
        )
    }
}

/// Where a cell stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Spot {
    /// The column of its core. Column 0 is where the commands start.
    at: usize,
    /// The blanks before it.
    gap: usize,
}

/// A comment line above or between the rows.
#[derive(Debug, Clone)]
struct Heading {
    open: String,
    words: Vec<String>,
}

/// A word of a heading. It has no column left of the commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Mark {
    at: Option<usize>,
    gap: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    rows: Vec<Vec<Spot>>,
    headings: Vec<Vec<Mark>>,
}

/// Neighbouring lines that share columns.
struct Table {
    rows: Vec<Row>,
    headings: Vec<Heading>,
    /// The columns that [`Row::base`] leaves out.
    indent: usize,
    /// How many leading words a row of numbers may have.
    labels: usize,
    /// The rows are the lines of one command.
    continued: bool,
}

impl Table {
    /// Cells in no column of their run may share one where this is the same.
    /// The lines of a command share theirs with its first line.
    fn level(&self, row: usize) -> usize {
        let row = usize::from(self.continued && row == 0 && self.rows.len() > 1).max(row);
        self.rows[row].base
    }
}

/// A cell, by row and place in the row.
type Place = (usize, usize);

/// Cells that stand under each other.
#[derive(Debug)]
struct Column {
    cells: Vec<Place>,
    edge: Edge,
    /// Where the first of its cells starts, and where its edge is.
    left: usize,
    edge_at: usize,
    /// The gap that the widest line before it leaves.
    loose: usize,
    /// It was found as a column, rather than as two cells that happen to
    /// stand under each other.
    found: bool,
    /// It stays where it is, unless its cells don't fit.
    fixed: bool,
}

/// The cells of one run of rows at one place, and what they look like.
struct Candidate {
    column: Column,
    run: usize,
    numeric: bool,
    special: bool,
    /// Most of the cells line up.
    majority: bool,
}

/// The most frequent of `values`, the smallest of them where two are, and how
/// often it is there.
fn most_common(values: impl Iterator<Item = usize>) -> (usize, usize) {
    let mut counts = BTreeMap::new();
    for value in values {
        *counts.entry(value).or_insert(0_usize) += 1;
    }
    counts.into_iter().fold(
        (0, 0),
        |best, (value, count)| {
            if count > best.1 { (value, count) } else { best }
        },
    )
}

/// `run` without the rows that nobody padded and that have their first option
/// at another place than the padded ones, such as `grid rowconfigure . 1 -weight 1`
/// below `grid .a  .b  -sticky ew`. Those come behind it.
fn split_kinds(table: &Table, state: &State, run: Vec<usize>) -> Vec<Vec<usize>> {
    let is_padded = |row: usize| {
        let cells = table.rows[row].cells.iter().zip(&state.rows[row]);
        cells
            .skip(1)
            .any(|(cell, spot)| !cell.content.is_special() && spot.gap > 1)
    };
    let padded = run.iter().copied().filter(|&row| is_padded(row));
    let (usual, _) = most_common(padded.filter_map(|row| table.rows[row].first_option()));
    if usual == 0 {
        return vec![run];
    }
    let (same, other): (Vec<usize>, Vec<usize>) = run.into_iter().partition(|&row| {
        is_padded(row)
            || table.rows[row]
                .first_option()
                .is_none_or(|option| option == usual)
    });
    vec![same, other]
}

/// What a set of cells votes for.
struct Vote {
    edge: Edge,
    members: Vec<Place>,
    /// The members have different gaps, so somebody lined them up.
    varied: bool,
}

/// Columns are judged on `state`, one place from the left after the other.
struct Finder<'t> {
    table: &'t Table,
    state: &'t State,
    config: &'t FormatterConfig,
    /// The rows with the same head, next to each other.
    runs: Vec<Vec<usize>>,
}

impl<'t> Finder<'t> {
    fn new(table: &'t Table, state: &'t State, config: &'t FormatterConfig) -> Self {
        let mut runs: Vec<Vec<usize>> = Vec::new();
        for (at, row) in table.rows.iter().enumerate() {
            match runs.last_mut() {
                Some(run) if table.rows[run[0]].head == row.head => run.push(at),
                _ => runs.push(vec![at]),
            }
        }
        if !config.alignment_marked {
            runs = runs
                .into_iter()
                .flat_map(|run| split_kinds(table, state, run))
                .collect();
        }
        Self {
            table,
            state,
            config,
            runs,
        }
    }

    fn cell(&self, (row, at): Place) -> &Cell {
        &self.table.rows[row].cells[at]
    }

    fn spot(&self, (row, at): Place) -> Spot {
        self.state.rows[row][at]
    }

    fn edge_at(&self, place: Place, edge: Edge) -> usize {
        self.spot(place).at + self.cell(place).edge(edge)
    }

    /// The blanks before the cell that nobody needs.
    fn padding(&self, place: Place) -> usize {
        self.spot(place).gap - least_gap(place).min(self.spot(place).gap)
    }

    /// The plain cells of `run` at place `at`.
    fn cells_at(&self, run: &[usize], at: usize) -> Vec<Place> {
        run.iter()
            .map(|&row| (row, at))
            .filter(|&(row, at)| at < self.table.rows[row].cells.len())
            .filter(|&place| !self.cell(place).content.is_special())
            .collect()
    }

    /// Whether most of `cells` are numbers.
    fn numeric(&self, cells: &[Place]) -> bool {
        let numbers = cells
            .iter()
            .filter(|&&place| self.cell(place).content.is_number())
            .count();
        numbers >= 2 && numbers * 10 >= cells.len() * 7
    }

    /// The edges that `cells` may have been lined up at, the likeliest first.
    fn edges(&self, run: &[usize], at: usize, cells: &[Place]) -> &'static [Edge] {
        if !self.numeric(cells) {
            return &[Edge::Start];
        }
        let fraction = cells.iter().any(|&place| match self.cell(place).content {
            Content::Number(_, point) => point < self.cell(place).core,
            _ => false,
        });
        let beside = |at: usize| self.numeric(&self.cells_at(run, at));
        match (
            fraction,
            fraction && (at > 0 && beside(at - 1) || beside(at + 1)),
        ) {
            (false, _) => &[Edge::Start, Edge::Digits, Edge::End],
            (true, false) => &[Edge::Start, Edge::Digits, Edge::Point, Edge::End],
            (true, true) => &[Edge::Point, Edge::Start, Edge::Digits, Edge::End],
        }
    }

    /// The edge at which most of `cells` line up. Their distance from the
    /// cell before counts too, as a ragged column further left moves them all.
    fn vote(&self, cells: &[Place], edges: &[Edge], previous: Option<Edge>) -> Vote {
        let mut best: Option<((usize, bool), Vote)> = None;
        for &edge in edges {
            let fixed: Vec<usize> = cells
                .iter()
                .map(|&place| self.edge_at(place, edge))
                .collect();
            let relative = previous
                .filter(|previous| *previous == edge || !edges.contains(previous))
                .filter(|_| cells.iter().all(|&(_, at)| at > 0))
                .map(|previous| {
                    cells
                        .iter()
                        .zip(&fixed)
                        .map(|(&(row, at), here)| here - self.edge_at((row, at - 1), previous))
                        .collect::<Vec<_>>()
                });
            for values in std::iter::once(fixed).chain(relative) {
                let (value, votes) = most_common(values.iter().copied());
                let members: Vec<Place> = cells
                    .iter()
                    .zip(&values)
                    .filter(|&(_, here)| *here == value)
                    .map(|(&place, _)| place)
                    .collect();
                let gaps: BTreeSet<usize> =
                    members.iter().map(|&place| self.spot(place).gap).collect();
                let varied = gaps.len() > 1;
                if best.as_ref().is_none_or(|(key, _)| (votes, varied) > *key) {
                    let vote = Vote {
                        edge,
                        members,
                        varied,
                    };
                    best = Some(((votes, varied), vote));
                }
            }
        }
        best.map_or(
            Vote {
                edge: Edge::Start,
                members: Vec::new(),
                varied: false,
            },
            |(_, vote)| vote,
        )
    }

    /// Whether a word of a heading stands over `left`.
    fn headed(&self, left: usize) -> bool {
        self.config.alignment_headings
            && self
                .state
                .headings
                .iter()
                .any(|words| words.iter().skip(1).any(|mark| mark.stands_over(left)))
    }

    /// Whether a padded cell of `row` starts at `left`.
    fn fills(&self, row: usize, left: usize) -> bool {
        let mut spots = self.state.rows[row].iter();
        spots.any(|spot| spot.at == left && spot.gap > 1)
    }

    /// What `cells` of a run look like as a column.
    fn judge(
        &self,
        run: usize,
        cells: Vec<Place>,
        edges: &[Edge],
        previous: Option<Edge>,
    ) -> Candidate {
        let Vote {
            edge,
            members,
            varied,
        } = self.vote(&cells, edges, previous);
        let (edge_at, _) = most_common(members.iter().map(|&place| self.edge_at(place, edge)));
        let left = members
            .iter()
            .filter(|&&place| self.edge_at(place, edge) == edge_at)
            .map(|&place| self.spot(place).at)
            .min()
            .unwrap_or_default();
        let votes = members.len();
        let options = members
            .iter()
            .filter(|&&(row, at)| self.table.rows[row].is_option(at))
            .count();
        let options = options * 2 > votes;
        let in_line: BTreeSet<Place> = members.iter().copied().collect();
        // A row with a word less or more may have another cell there.
        let cells: Vec<Place> = cells
            .into_iter()
            .filter(|place| {
                in_line.contains(place)
                    || self.table.rows[place.0].is_option(place.1) == options
                        && !self.fills(place.0, left)
            })
            .collect();
        let majority = votes >= self.config.alignment_min_rows
            && votes * 100 > cells.len() * self.config.alignment_majority;
        let padded = members.iter().any(|&place| self.padding(place) > 0);
        let widest = cells
            .iter()
            .rev()
            .max_by_key(|&&place| self.spot(place).at - self.spot(place).gap);
        let loose = if widest.is_some_and(|place| place.1 > 0 && in_line.contains(place)) {
            members
                .iter()
                .map(|&place| self.padding(place))
                .min()
                .unwrap_or_default()
        } else {
            0
        };
        let headed = self.headed(left) && cells.iter().any(|&place| self.padding(place) > 0);
        let found =
            majority && padded && (varied || votes == cells.len() || cells.len() >= 3) || headed;
        Candidate {
            run,
            numeric: self.numeric(&cells),
            special: cells
                .first()
                .is_some_and(|&place| self.cell(place).content.is_special()),
            majority,
            column: Column {
                cells,
                edge,
                left,
                edge_at,
                loose,
                found,
                fixed: headed,
            },
        }
    }

    /// Every set of cells that may be a column.
    fn candidates(&self) -> Vec<Candidate> {
        let mut out = Vec::new();
        for (number, run) in self.runs.iter().enumerate() {
            let most = run
                .iter()
                .map(|&row| self.table.rows[row].cells.len())
                .max()
                .unwrap_or_default();
            let mut previous = None;
            for at in 0..most {
                let cells = self.cells_at(run, at);
                if cells.len() < 2 && (cells.is_empty() || self.table.headings.is_empty()) {
                    previous = None;
                    continue;
                }
                if at == 0 && !self.numeric(&cells) {
                    continue;
                }
                let edges = self.edges(run, at, &cells);
                let candidate = self.judge(number, cells, edges, previous);
                previous = Some(candidate.column.edge);
                out.push(candidate);
            }
        }
        for special in [Content::Comment, Content::Backslash] {
            if special == Content::Comment && !self.config.alignment_comments {
                continue;
            }
            let cells: Vec<Place> = self
                .table
                .rows
                .iter()
                .enumerate()
                .filter_map(|(row, line)| Some((row, line.cells.len().checked_sub(1)?)))
                .filter(|&place| place.1 > 0 && self.cell(place).content == special)
                .collect();
            if cells.len() >= 2 {
                out.push(self.judge(usize::MAX, cells, &[Edge::Start], None));
            }
        }
        out
    }

    /// Numbers in at least three rows and two columns are a table as a whole:
    /// one padded column shows it. Enough rows of nothing but numbers need no
    /// padding.
    fn find_numbers(&self, candidates: &mut [Candidate]) {
        let many: BTreeMap<(usize, usize), usize> = candidates
            .iter()
            .filter(|one| !one.special && one.numeric && one.column.cells.len() >= 3)
            .map(|one| ((one.run, one.column.cells[0].1), one.column.cells.len()))
            .collect();
        let in_matrix = |one: &Candidate| {
            let at = one.column.cells[0].1;
            let beside = |at: usize| {
                many.get(&(one.run, at))
                    .is_some_and(|count| count * 10 >= one.column.cells.len() * 7)
            };
            many.contains_key(&(one.run, at))
                && !one.special
                && (at > 0 && beside(at - 1) || beside(at + 1))
        };
        for (number, run) in self.runs.iter().enumerate() {
            let members: Vec<usize> = (0..candidates.len())
                .filter(|&at| candidates[at].run == number && in_matrix(&candidates[at]))
                .collect();
            let Some(first) = members
                .iter()
                .map(|&at| candidates[at].column.cells[0].1)
                .min()
            else {
                continue;
            };
            let lined_up = members
                .iter()
                .filter(|&&at| candidates[at].majority)
                .count();
            if members.iter().any(|&at| candidates[at].column.found)
                || self.only_numbers(run, first) && lined_up * 2 > members.len()
            {
                for at in members {
                    candidates[at].column.found = true;
                }
            }
        }
    }

    /// Whether `run` is a table of numbers from place `first` on.
    fn only_numbers(&self, run: &[usize], first: usize) -> bool {
        let least = self.config.alignment_number_rows;
        let cells = |row: usize| {
            let cells = &self.table.rows[row].cells;
            let special = cells.last().is_some_and(|cell| cell.content.is_special());
            &cells[..cells.len() - usize::from(special)]
        };
        least > 0
            && run.len() >= least
            && first <= self.table.labels
            && run.iter().all(|&row| {
                cells(row).len() == cells(run[0]).len()
                    && cells(row)
                        .get(first..)
                        .is_some_and(|cells| cells.iter().all(|cell| cell.content.is_number()))
            })
    }

    /// The columns of the table.
    fn columns(&self) -> Vec<Column> {
        let mut candidates = self.candidates();
        self.find_numbers(&mut candidates);
        let wanted = match self.config.alignment_numbers {
            NumberAlignment::Auto => None,
            NumberAlignment::Left => Some(Edge::Start),
            NumberAlignment::Right => Some(Edge::End),
            NumberAlignment::Decimal => Some(Edge::Point),
        };
        let mut columns = Vec::new();
        for mut one in candidates {
            one.column.found |=
                self.config.alignment_marked && !one.special && one.column.cells.len() >= 2;
            if !one.column.found {
                continue;
            }
            if let Some(edge) = wanted.filter(|_| one.numeric) {
                one.column.edge = edge;
                let here = one
                    .column
                    .cells
                    .iter()
                    .map(|&place| self.edge_at(place, edge));
                one.column.edge_at = most_common(here).0;
            }
            columns.push(one.column);
        }
        self.add_strays(&mut columns);
        columns
    }

    /// Cells in no column stay under each other where two of them, or one and
    /// a column, start at the same place and one is padded.
    fn add_strays(&self, columns: &mut Vec<Column>) {
        let taken: BTreeSet<Place> = columns
            .iter()
            .flat_map(|column| column.cells.iter().copied())
            .collect();
        let mut free: BTreeMap<(usize, usize), Vec<Place>> = BTreeMap::new();
        for (row, line) in self.table.rows.iter().enumerate() {
            for at in 1..line.cells.len() {
                let place = (row, at);
                if !taken.contains(&place) && !self.cell(place).content.is_special() {
                    free.entry((self.table.level(row), self.spot(place).at))
                        .or_default()
                        .push(place);
                }
            }
        }
        for ((base, left), cells) in free {
            let column = columns.iter_mut().find(|column| {
                let first = column.cells[0];
                column.left == left
                    && matches!(column.edge, Edge::Start | Edge::Digits)
                    && self.table.level(first.0) == base
                    && !self.cell(first).content.is_special()
            });
            if let Some(column) = column {
                let padded = cells.into_iter().filter(|&place| self.spot(place).gap > 1);
                column.cells.extend(padded);
            } else if cells.len() > 1 && cells.iter().any(|&place| self.spot(place).gap > 1) {
                columns.push(Column {
                    cells,
                    edge: Edge::Start,
                    left,
                    edge_at: left,
                    loose: 0,
                    found: false,
                    fixed: false,
                });
            }
        }
    }

    /// The columns of `preserve`: cells that start, or numbers that end, under
    /// each other, one of them padded. They stay where they are.
    fn standing_columns(&self) -> Vec<Column> {
        let mut taken = BTreeSet::new();
        let mut columns = Vec::new();
        for edge in [Edge::Start, Edge::End] {
            let mut standing: BTreeMap<(usize, usize, Content), Vec<Place>> = BTreeMap::new();
            for (row, line) in self.table.rows.iter().enumerate() {
                for (at, cell) in line.cells.iter().enumerate().skip(1) {
                    let usable = match cell.content {
                        Content::Comment => self.config.alignment_comments && edge == Edge::Start,
                        Content::Number(..) => true,
                        _ => edge == Edge::Start,
                    };
                    if usable && !taken.contains(&(row, at)) {
                        let content = if cell.content.is_special() {
                            cell.content
                        } else {
                            Content::Word
                        };
                        let base = if cell.content.is_special() {
                            0
                        } else {
                            self.table.level(row)
                        };
                        standing
                            .entry((self.edge_at((row, at), edge), base, content))
                            .or_default()
                            .push((row, at));
                    }
                }
            }
            for ((edge_at, ..), cells) in standing {
                let rows: BTreeSet<usize> = cells.iter().map(|place| place.0).collect();
                if rows.len() < 2 || !cells.iter().any(|&place| self.padding(place) > 0) {
                    continue;
                }
                taken.extend(cells.iter().copied());
                let left = cells.iter().map(|&place| self.spot(place).at).min();
                columns.push(Column {
                    cells,
                    edge,
                    left: left.unwrap_or_default(),
                    edge_at,
                    loose: 0,
                    found: true,
                    fixed: true,
                });
            }
        }
        columns
    }
}

/// The blanks that a cell needs before it.
const fn least_gap((_, at): Place) -> usize {
    if at == 0 { 0 } else { 1 }
}

impl Mark {
    /// Whether the word stands apart, and over a column at `left`.
    fn stands_over(&self, left: usize) -> bool {
        self.gap >= 2 && self.at.is_some_and(|at| at.abs_diff(left) <= 1)
    }
}

/// Columns that get one place, as they had one before.
struct Tie {
    columns: Vec<usize>,
    /// Where their edge goes, once they are placed.
    edge_at: Option<usize>,
}

/// Places the cells of a table.
struct Placer<'t> {
    table: &'t Table,
    state: &'t State,
    config: &'t FormatterConfig,
    columns: Vec<Column>,
    ties: Vec<Tie>,
    /// The column of each cell, unless it left it.
    column_of: Vec<Vec<Option<usize>>>,
    /// Rows whose inner cells take part, so that those need one blank only.
    inner_used: Vec<bool>,
    spots: Vec<Vec<Spot>>,
}

impl<'t> Placer<'t> {
    fn new(
        table: &'t Table,
        state: &'t State,
        config: &'t FormatterConfig,
        columns: Vec<Column>,
    ) -> Self {
        let mut column_of: Vec<Vec<Option<usize>>> = table
            .rows
            .iter()
            .map(|row| vec![None; row.cells.len()])
            .collect();
        let mut inner_used = vec![false; table.rows.len()];
        let mut grouped: BTreeMap<(usize, Edge, usize), Vec<usize>> = BTreeMap::new();
        for (index, column) in columns.iter().enumerate() {
            for &(row, at) in &column.cells {
                column_of[row][at] = Some(index);
                inner_used[row] |= table.rows[row].cells[at].inner;
            }
            let first = column.cells[0];
            let base = if table.rows[first.0].cells[first.1].content.is_special() {
                usize::MAX
            } else {
                table.level(first.0)
            };
            grouped
                .entry((column.left, column.edge, base))
                .or_default()
                .push(index);
        }
        let mut ties: Vec<Tie> = grouped
            .into_values()
            .map(|columns| Tie {
                columns,
                edge_at: None,
            })
            .collect();
        ties.sort_by_key(|tie| {
            let column = &columns[tie.columns[0]];
            (column.left, column.cells[0].1)
        });
        Self {
            table,
            state,
            config,
            columns,
            ties,
            column_of,
            inner_used,
            spots: Vec::new(),
        }
    }

    /// The blanks before a cell that stands in no column.
    fn own_gap(&self, place: Place) -> usize {
        let (row, at) = place;
        if at == 0 || self.table.rows[row].cells[at].inner && !self.inner_used[row] {
            self.state.rows[row][at].gap
        } else {
            1
        }
    }

    /// The blanks a cell of a column needs.
    fn needed_gap(&self, place: Place) -> usize {
        least_gap(place).min(self.own_gap(place))
    }

    /// The column behind the brackets of the cell before `place`.
    fn end_before(&self, (row, at): Place) -> usize {
        let line = &self.table.rows[row];
        match at.checked_sub(1) {
            Some(before) => {
                let cell = &line.cells[before];
                self.spots[row][before].at + cell.core + cell.after
            }
            None => line.base,
        }
    }

    /// The first column that the edge of the cell fits at.
    fn nearest(&self, place: Place, edge: Edge) -> usize {
        let cell = &self.table.rows[place.0].cells[place.1];
        self.end_before(place) + self.needed_gap(place) + cell.edge(edge)
    }

    /// Put the cells of `row` up to `end` behind each other.
    fn advance(&mut self, row: usize, end: usize) {
        while self.spots[row].len() < end {
            let place = (row, self.spots[row].len());
            let gap = self.own_gap(place);
            let at = self.end_before(place) + gap;
            self.spots[row].push(Spot { at, gap });
        }
    }

    /// Place every cell, from the left to the right.
    fn place(&mut self) {
        self.spots = vec![Vec::new(); self.table.rows.len()];
        for index in 0..self.ties.len() {
            let mut members = Vec::new();
            for &column in &self.ties[index].columns {
                let cells = self.columns[column].cells.iter();
                let live = cells
                    .filter(|&&(row, at)| self.column_of[row][at] == Some(column))
                    .filter(|&&(row, at)| self.spots[row].len() <= at);
                members.extend(live.map(|&place| (place, self.columns[column].edge)));
            }
            let mut edge_at = None;
            for &((row, at), edge) in &members {
                self.advance(row, at);
                edge_at = edge_at.max(Some(self.nearest((row, at), edge)));
            }
            self.ties[index].edge_at = edge_at;
            let Some(mut edge_at) = edge_at else {
                continue;
            };
            let tied = self.ties[index].columns.iter().map(|&at| &self.columns[at]);
            if tied.clone().any(|column| column.fixed) {
                edge_at = edge_at.max(self.columns[self.ties[index].columns[0]].edge_at);
            } else {
                let loose = tied.map(|column| column.loose).min().unwrap_or_default();
                if loose < self.config.alignment_max_gap {
                    edge_at += loose;
                }
            }
            self.ties[index].edge_at = Some(edge_at);
            for ((row, at), edge) in members {
                let cell = &self.table.rows[row].cells[at];
                let start = edge_at - cell.edge(edge);
                let gap = start - self.end_before((row, at));
                self.spots[row].push(Spot { at: start, gap });
            }
        }
        for row in 0..self.table.rows.len() {
            self.advance(row, self.table.rows[row].cells.len());
        }
    }

    fn leave(&mut self, (row, at): Place) {
        self.column_of[row][at] = None;
    }

    fn live(&self, column: usize) -> Vec<Place> {
        self.columns[column]
            .cells
            .iter()
            .copied()
            .filter(|&(row, at)| self.column_of[row][at] == Some(column))
            .collect()
    }

    /// Take `cells` out of `column`, and the others too where no more than
    /// half of them are left.
    fn shrink(&mut self, column: usize, cells: &[Place]) {
        for &place in cells {
            self.leave(place);
        }
        let live = self.live(column);
        if live.len() * 2 <= self.columns[column].cells.len() {
            for place in live {
                self.leave(place);
            }
        }
    }

    /// Let go the names that push a column further than the setting allows.
    /// True when there was one.
    fn narrow(&mut self) -> bool {
        let most = self.config.alignment_max_widen;
        let wide = self
            .ties
            .iter()
            .filter_map(|tie| Some((tie, tie.edge_at?)))
            .flat_map(|(tie, edge_at)| tie.columns.iter().map(move |&column| (column, edge_at)))
            .filter(|&(column, edge_at)| {
                let column = &self.columns[column];
                column.found && edge_at > column.edge_at + most
            })
            .min_by_key(|&(column, _)| self.columns[column].edge_at);
        let Some((index, _)) = wide else {
            return false;
        };
        let live = self.live(index);
        let column = &self.columns[index];
        let reach = |place: Place| self.nearest(place, column.edge);
        let mut far: Vec<Place> = live
            .iter()
            .copied()
            .filter(|&place| reach(place) > column.edge_at + most)
            .collect();
        if far.is_empty() {
            far.extend(live.iter().copied().max_by_key(|&place| reach(place)));
        }
        self.shrink(index, &far);
        !far.is_empty()
    }

    /// By how many bytes padding pushes `row` over the limit.
    fn excess(&self, row: usize) -> usize {
        let limit = self.config.max_line_length;
        let line = &self.table.rows[row];
        let (all, special) = line.bytes();
        let gaps = |special: bool| -> (usize, usize) {
            line.cells
                .iter()
                .enumerate()
                .filter(|(_, cell)| special || !cell.content.is_special())
                .fold((0, 0), |(own, now), (at, _)| {
                    (own + self.own_gap((row, at)), now + self.spots[row][at].gap)
                })
        };
        for (bytes, (own, now)) in [(all, gaps(true)), (all - special, gaps(false))] {
            if bytes + own <= limit {
                return (bytes + now).saturating_sub(limit);
            }
        }
        0
    }

    /// Let go what makes a line too long. True when something moved.
    fn shorten(&mut self) -> bool {
        let long: BTreeSet<usize> = (0..self.table.rows.len())
            .filter(|&row| self.excess(row) > 0)
            .collect();
        let Some(&first) = long.first() else {
            return false;
        };
        // Comments and backslashes give way first.
        let mut special: BTreeMap<usize, Vec<Place>> = BTreeMap::new();
        for &row in &long {
            for (at, cell) in self.table.rows[row].cells.iter().enumerate() {
                if cell.content.is_special()
                    && let Some(column) = self.column_of[row][at]
                {
                    special.entry(column).or_default().push((row, at));
                }
            }
        }
        if !special.is_empty() {
            for (column, cells) in special {
                self.shrink(column, &cells);
            }
            return true;
        }
        let padded = (0..self.table.rows[first].cells.len())
            .rev()
            .filter_map(|at| Some((at, self.column_of[first][at]?)))
            .max_by_key(|&(at, _)| self.spots[first][at].gap);
        let Some((at, index)) = padded else {
            return false;
        };
        let column = &self.columns[index];
        let live = self.live(index);
        // The names that push the column out, against the lines that are too
        // long: the smaller group goes.
        let edge_at = self.spots[first][at].at + self.table.rows[first].cells[at].edge(column.edge);
        let fits = edge_at.saturating_sub(self.excess(first));
        let (names, lines): (Vec<Place>, Vec<Place>) = (
            live.iter()
                .copied()
                .filter(|&place| self.nearest(place, column.edge) > fits)
                .collect(),
            live.iter()
                .copied()
                .filter(|place| long.contains(&place.0))
                .collect(),
        );
        let leaving = if !names.is_empty() && names.len() <= lines.len() && !column.fixed {
            names
        } else {
            lines
        };
        self.shrink(index, &leaving);
        true
    }

    /// Where the words of the headings go: those over a column go with it.
    fn headings(&self) -> Vec<Vec<Mark>> {
        let over = |mark: &Mark| {
            self.ties.iter().find_map(|tie| {
                let column = tie.columns.iter().map(|&at| &self.columns[at]);
                let column = column
                    .filter(|column| column.found)
                    .find(|column| mark.stands_over(column.left))?;
                let at = mark.at? + tie.edge_at?;
                Some(at.saturating_sub(column.edge_at))
            })
        };
        let indent = self.table.indent;
        self.table
            .headings
            .iter()
            .zip(&self.state.headings)
            .map(|(heading, marks)| {
                let mut end = column_after(0, &heading.open);
                let mut bytes = heading.open.len();
                let mut moved = Vec::with_capacity(marks.len());
                for (at, (word, mark)) in heading.words.iter().zip(marks).enumerate() {
                    let target = over(mark).filter(|_| at > 0);
                    let start = target.map_or(end + mark.gap, |to| (indent + to).max(end + 1));
                    moved.push(Mark {
                        at: start.checked_sub(indent),
                        gap: start - end,
                    });
                    bytes += start - end + word.len();
                    end = start + width(word);
                }
                let own = heading.bytes(marks);
                if bytes > self.config.max_line_length.max(own) {
                    marks.clone()
                } else {
                    moved
                }
            })
            .collect()
    }
}

impl Heading {
    fn bytes(&self, marks: &[Mark]) -> usize {
        let words = self.words.iter().zip(marks);
        self.open.len()
            + words
                .map(|(word, mark)| word.len() + mark.gap)
                .sum::<usize>()
    }

    fn text(&self, marks: &[Mark]) -> String {
        let mut text = self.open.clone();
        for (word, mark) in self.words.iter().zip(marks) {
            text.extend(std::iter::repeat_n(' ', mark.gap));
            text.push_str(word);
        }
        text
    }
}

/// The layout that follows from `state`. `None` where no place for the cells
/// keeps the lines short enough.
fn step(table: &Table, state: &State, config: &FormatterConfig) -> Option<State> {
    let finder = Finder::new(table, state, config);
    let columns = match config.alignment {
        Alignment::Collapse => Vec::new(),
        Alignment::Preserve => finder.standing_columns(),
        Alignment::Align => finder.columns(),
    };
    let cells: usize = columns.iter().map(|column| column.cells.len()).sum();
    let mut placer = Placer::new(table, state, config, columns);
    // Each round but the last takes a cell out of its column.
    for _ in 0..=cells.min(200) {
        placer.place();
        if !placer.narrow() && !placer.shorten() {
            return Some(State {
                headings: placer.headings(),
                rows: placer.spots,
            });
        }
    }
    None
}

/// `state` after as many rounds as it takes until nothing moves.
fn repeat(table: &Table, mut state: State, config: &FormatterConfig) -> Option<State> {
    for _ in 0..MAX_ROUNDS {
        let next = step(table, &state, config)?;
        if next == state {
            return Some(state);
        }
        state = next;
    }
    None
}

impl Table {
    /// The state with no padding, as if the text had been written so.
    fn plain(&self, state: &State) -> State {
        let rows = self
            .rows
            .iter()
            .zip(&state.rows)
            .map(|(row, spots)| {
                let mut end = row.base;
                row.cells
                    .iter()
                    .zip(spots)
                    .enumerate()
                    .map(|(place, (cell, spot))| {
                        let gap = if place == 0 || cell.inner {
                            spot.gap
                        } else {
                            1
                        };
                        let at = end + gap;
                        end = at + cell.core + cell.after;
                        Spot { at, gap }
                    })
                    .collect()
            })
            .collect();
        State {
            rows,
            headings: state.headings.clone(),
        }
    }

    /// The layout of the table. It is the same when the finished text is laid
    /// out again.
    fn settle(&self, state: State, config: &FormatterConfig) -> State {
        let plain = self.plain(&state);
        repeat(self, state, config)
            .or_else(|| repeat(self, plain.clone(), config))
            .unwrap_or(plain)
    }

    fn row_text(&self, row: usize, state: &State) -> String {
        let line = &self.rows[row];
        let mut text = line.open.clone();
        for (cell, spot) in line.cells.iter().zip(&state.rows[row]) {
            text.extend(std::iter::repeat_n(' ', spot.gap));
            text.push_str(&cell.text);
        }
        text
    }
}
