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

//! Tcl 9.1 normalization and extended grapheme-cluster operations.

use tcl_dialect::TclVersion;
use tcl_syntax::value::ValueOps;
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

use crate::CmdError;
use crate::prefix::OptionTable;
use crate::string::units;

pub const NORMALISATION_SUBCOMMANDS: &[&str] = &["tonfc", "tonfd", "tonfkc", "tonfkd"];
pub const GRAPHEME_SUBCOMMANDS: &[&str] = &[
    "index", "length", "next", "offset", "prev", "range", "reverse", "split",
];

/// The one release with these commands.
const RELEASE: TclVersion = TclVersion::V9_1;

fn wrong_args(command: &str, tail: &str) -> CmdError {
    CmdError::wrong_args(&format!("{command} {tail}"))
}

/// The option names the `unicode` normalisation subcommands accept.
pub const NORMALISE_OPTIONS: &[&str] = &["-profile"];

/// Normalise a string under the optional `strict` or `replace` profile.
///
/// # Errors
/// Invalid option syntax, or half of a surrogate pair in strict mode.
pub fn normalise<O: ValueOps>(
    ops: &mut O,
    command: &str,
    sub: &str,
    args: &[O::Value],
) -> Result<O::Value, CmdError> {
    let (text, strict) = match args {
        [text] => (text, true),
        [option, profile, text] => {
            OptionTable::abbreviating("option", NORMALISE_OPTIONS)
                .index_of_str(&ops.try_as_str(option)?)?;
            let profile = ops.try_as_str(profile)?;
            let strict = match profile.as_ref() {
                "strict" => true,
                "replace" => false,
                _ => {
                    return Err(CmdError::new(format!(
                        "Invalid value \"{profile}\" supplied for option \"-profile\". Must be \"strict\" or \"replace\"."
                    )));
                }
            };
            (text, strict)
        }
        _ => return Err(wrong_args(command, "?-profile PROFILE? STRING")),
    };
    let points = units::characters(ops, text, RELEASE)?;
    let text = points
        .iter()
        .enumerate()
        .map(|(index, &point)| match char::from_u32(point) {
            Some(character) => Ok(character),
            None if strict => Err(CmdError::with_error_code(
                format!("unexpected character at index {index}: 'U+{point:06X}'"),
                format!("TCL ENCODING ILLEGALSEQUENCE {index}"),
            )),
            None => Ok(char::REPLACEMENT_CHARACTER),
        })
        .collect::<Result<String, _>>()?;
    let result = match sub {
        "tonfc" => text.nfc().collect(),
        "tonfd" => text.nfd().collect(),
        "tonfkc" => text.nfkc().collect(),
        "tonfkd" => text.nfkd().collect(),
        _ => unreachable!("normalisation subcommand"),
    };
    Ok(ops.new_string(result))
}

/// A string split where its extended grapheme clusters start. Half of a
/// surrogate pair is a cluster of its own.
pub struct Clusters {
    points: Vec<u32>,
    /// Where each cluster starts, and the end of the string.
    bounds: Vec<usize>,
}

impl Clusters {
    fn of<O: ValueOps>(ops: &mut O, text: &O::Value) -> Result<Self, CmdError> {
        let points = units::characters(ops, text, RELEASE)?;
        Ok(Self::new(points))
    }

    fn new(points: Vec<u32>) -> Self {
        let text: String = points
            .iter()
            .map(|&point| char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
        let mut bounds = vec![0];
        let mut end = 0;
        for cluster in text.graphemes(true) {
            end += cluster.chars().count();
            bounds.push(end);
        }
        Self { points, bounds }
    }

    fn count(&self) -> usize {
        self.bounds.len() - 1
    }

    /// The characters of the clusters from `first` up to `end`.
    fn span(&self, first: usize, end: usize) -> &[u32] {
        &self.points[self.bounds[first]..self.bounds[end]]
    }

    fn value<O: ValueOps>(&self, ops: &mut O, cluster: usize) -> O::Value {
        units::value(ops, self.span(cluster, cluster + 1), RELEASE)
    }
}

/// A checked grapheme invocation. The caller reads and writes an index
/// variable in its own scope.
pub enum GraphemeCall<V> {
    Value(V),
    Cursor {
        text: Vec<u32>,
        variable: V,
        forwards: bool,
    },
}

/// Evaluate a grapheme operation or prepare a cursor operation.
///
/// # Errors
/// Invalid arity or grapheme index.
pub fn grapheme<O: ValueOps>(
    ops: &mut O,
    command: &str,
    sub: &str,
    args: &[O::Value],
) -> Result<GraphemeCall<O::Value>, CmdError> {
    let (count, usage) = match sub {
        "index" | "offset" => (2, "string grIndex"),
        "range" => (3, "string grFirst grLast"),
        "next" | "prev" => (2, "string indexVar"),
        _ => (1, "string"),
    };
    if args.len() != count {
        return Err(wrong_args(command, usage));
    }
    if matches!(sub, "next" | "prev") {
        return Ok(GraphemeCall::Cursor {
            text: units::characters(ops, &args[0], RELEASE)?,
            variable: args[1].clone(),
            forwards: sub == "next",
        });
    }
    let clusters = Clusters::of(ops, &args[0])?;
    let count = clusters.count();
    let value = match sub {
        "length" => ops.new_int(as_index(count)),
        "split" => {
            let elements = (0..count).map(|at| clusters.value(ops, at)).collect();
            ops.new_list(elements)
        }
        "reverse" => {
            let points: Vec<u32> = (0..count)
                .rev()
                .flat_map(|at| clusters.span(at, at + 1))
                .copied()
                .collect();
            units::value(ops, &points, RELEASE)
        }
        "range" => {
            let first = crate::index::resolve(&ops.try_as_str(&args[1])?, count)?;
            let last = crate::index::resolve(&ops.try_as_str(&args[2])?, count)?;
            let first = usize::try_from(first.max(0)).unwrap_or(count);
            let end = usize::try_from(last.saturating_add(1))
                .unwrap_or(0)
                .min(count);
            if first < end {
                units::value(ops, clusters.span(first, end), RELEASE)
            } else {
                ops.empty()
            }
        }
        _ => {
            let at = crate::index::resolve(&ops.try_as_str(&args[1])?, count)?;
            let at = usize::try_from(at).ok().filter(|&at| at < count);
            match (sub, at) {
                ("offset", at) => ops.new_int(at.map_or(-1, |at| as_index(clusters.bounds[at]))),
                (_, Some(at)) => clusters.value(ops, at),
                (_, None) => ops.empty(),
            }
        }
    };
    Ok(GraphemeCall::Value(value))
}

/// Step from the character index `cursor` holds, returning the cluster there
/// and the new cursor.
///
/// # Errors
/// The cursor is not an index.
pub fn step<O: ValueOps>(
    ops: &mut O,
    text: &[u32],
    cursor: Option<&str>,
    forwards: bool,
) -> Result<(O::Value, i64), CmdError> {
    let len = text.len();
    let cursor = match cursor {
        Some(spec) => crate::index::resolve(spec, len.saturating_add(1))?.max(0),
        None if forwards => 0,
        None => as_index(len),
    };
    if forwards && cursor >= as_index(len) {
        return Ok((ops.empty(), cursor));
    }
    let at = usize::try_from(cursor).unwrap_or(len).min(len);
    let (start, end) = if forwards {
        (at, at + Clusters::new(text[at..].to_vec()).bounds[1])
    } else {
        let before = Clusters::new(text[..at].to_vec());
        (before.bounds[before.count().saturating_sub(1)], at)
    };
    let value = units::value(ops, &text[start..end], RELEASE);
    Ok((value, as_index(if forwards { end } else { start })))
}

fn as_index(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}
