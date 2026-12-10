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
use tcl_platform::SystemEncoding;
use tcl_syntax::text::TclText;
use tcl_syntax::value::ValueOps;
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

use crate::CmdError;
use crate::channel::EncodingProfile;
use crate::ensemble::{resolve_subcommand, unknown_subcommand_message};
use crate::prefix::OptionTable;

pub const NORMALISATION_SUBCOMMANDS: &[&str] = &["tonfc", "tonfd", "tonfkc", "tonfkd"];
pub const GRAPHEME_SUBCOMMANDS: &[&str] = &[
    "index", "length", "next", "offset", "prev", "range", "reverse", "split",
];

/// Resolve a built-in Unicode ensemble subcommand and format its lookup error.
///
/// # Errors
/// The command has no subcommand, or its subcommand is unknown or ambiguous.
pub fn select(
    command: &str,
    subcommands: &[&'static str],
    word: Option<&str>,
) -> Result<&'static str, CmdError> {
    let word = word.ok_or_else(|| wrong_args(command, "subcommand ?arg ...?"))?;
    resolve_subcommand(subcommands, word.as_bytes(), true)
        .map(|index| subcommands[index])
        .ok_or_else(|| {
            CmdError::with_error_code(
                String::from_utf8_lossy(&unknown_subcommand_message(
                    subcommands,
                    word.as_bytes(),
                    true,
                    b"",
                )),
                tcl_syntax::list::join_list(["TCL", "LOOKUP", "SUBCOMMAND", word]),
            )
        })
}

fn wrong_args(command: &str, tail: &str) -> CmdError {
    CmdError::with_error_code(
        format!("wrong # args: should be \"{command} {tail}\""),
        "TCL WRONGARGS",
    )
}

/// The option names the `unicode` normalisation subcommands accept.
pub const NORMALISE_OPTIONS: &[&str] = &["-profile"];

/// Normalize a Tcl string with Tcl's optional strict or replace profile.
///
/// # Errors
/// Invalid option syntax or isolated surrogates in strict mode.
pub fn normalise<O: ValueOps>(
    ops: &mut O,
    command: &str,
    sub: &str,
    args: &[O::Value],
) -> Result<O::Value, CmdError> {
    let (text, profile) = match args {
        [text] => (text, EncodingProfile::Strict),
        [option, profile, text] => {
            OptionTable::abbreviating("option", NORMALISE_OPTIONS)
                .index_of_str(&ops.as_str(option))?;
            let profile = ops.as_str(profile);
            let mode = match profile.as_ref() {
                "strict" => EncodingProfile::Strict,
                "replace" => EncodingProfile::Replace,
                _ => {
                    return Err(CmdError::new(format!(
                        "Invalid value \"{profile}\" supplied for option \"-profile\". Must be \"strict\" or \"replace\"."
                    )));
                }
            };
            (text, mode)
        }
        _ => return Err(wrong_args(command, "?-profile PROFILE? STRING")),
    };
    let text = ops.as_text(text);
    let converted;
    let text = if let Some(text) = text.as_utf8() {
        text
    } else {
        converted = crate::encoding::convert_text_to(
            &text,
            SystemEncoding::Utf8,
            TclVersion::V9_1,
            profile,
        );
        if let Some(failure) = converted.failure {
            return Err(failure.error);
        }
        std::str::from_utf8(&converted.value).expect("Unicode encoding returns UTF-8")
    };
    let result = match sub {
        "tonfc" => text.nfc().collect(),
        "tonfd" => text.nfd().collect(),
        "tonfkc" => text.nfkc().collect(),
        "tonfkd" => text.nfkd().collect(),
        _ => unreachable!("normalization subcommand"),
    };
    Ok(ops.new_string(result))
}

/// Checked grapheme invocation. The caller uses the current Tcl scope to
/// read and write an index variable.
pub enum GraphemeCall<V> {
    Value(V),
    Cursor {
        text: TclText,
        variable: V,
        forwards: bool,
    },
}

/// Evaluate a grapheme operation or prepare a variable-index cursor operation.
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
    let text = ops.as_character_text(&args[0]);
    if matches!(sub, "next" | "prev") {
        return Ok(GraphemeCall::Cursor {
            text,
            variable: args[1].clone(),
            forwards: sub == "next",
        });
    }
    let unicode = text.to_unicode();
    let clusters = unicode.grapheme_indices(true);
    let value = match sub {
        "length" => ops.new_int(as_index(clusters.count())),
        "split" => {
            let elements = clusters
                .map(|(start, part)| text_slice(ops, &text, start, start + part.len()))
                .collect();
            ops.new_list(elements)
        }
        "reverse" => {
            let bytes = clusters
                .rev()
                .flat_map(|(start, part)| {
                    text.as_bytes()[start..start + part.len()].iter().copied()
                })
                .collect();
            ops.new_text(TclText::from_bytes(bytes))
        }
        _ => grapheme_indexed(ops, sub, args, &text, &unicode)?,
    };
    Ok(GraphemeCall::Value(value))
}

fn grapheme_indexed<O: ValueOps>(
    ops: &mut O,
    sub: &str,
    args: &[O::Value],
    text: &TclText,
    unicode: &str,
) -> Result<O::Value, CmdError> {
    let mut clusters = unicode.grapheme_indices(true);
    let count = clusters.clone().count();
    let first = crate::index::resolve(&ops.as_str(&args[1]), count)?;
    if sub == "range" {
        let last = crate::index::resolve(&ops.as_str(&args[2]), count)?;
        let first = usize::try_from(first.max(0)).unwrap_or(count);
        let last = last.min(as_index(count) - 1);
        let Some(span) = usize::try_from(last)
            .ok()
            .and_then(|last| last.checked_sub(first))
        else {
            return Ok(ops.empty());
        };
        let (start, first_cluster) = clusters.nth(first).expect("first is in range");
        let end = if span == 0 {
            start + first_cluster.len()
        } else {
            let (start, part) = clusters.nth(span - 1).expect("last is in range");
            start + part.len()
        };
        return Ok(text_slice(ops, text, start, end));
    }
    let cluster = usize::try_from(first)
        .ok()
        .filter(|index| *index < count)
        .and_then(|index| clusters.nth(index));
    if sub == "offset" {
        Ok(
            ops.new_int(
                cluster.map_or(-1, |(start, _)| as_index(unicode[..start].chars().count())),
            ),
        )
    } else if let Some((start, part)) = cluster {
        Ok(text_slice(ops, text, start, start + part.len()))
    } else {
        Ok(ops.empty())
    }
}

/// Step from a Tcl character index, returning the cluster and new cursor.
///
/// # Errors
/// A supplied cursor is not a Tcl index.
pub fn step<O: ValueOps>(
    ops: &mut O,
    text: &TclText,
    cursor: Option<&str>,
    forwards: bool,
) -> Result<(O::Value, i64), CmdError> {
    let unicode = text.to_unicode();
    let len = unicode.chars().count();
    let cursor = match cursor {
        Some(spec) => crate::index::resolve(spec, len.saturating_add(1))?.max(0),
        None if forwards => 0,
        None => as_index(len),
    };
    if forwards && cursor >= as_index(len) {
        return Ok((ops.empty(), cursor));
    }
    let cursor = cursor.min(as_index(len));
    let at = unicode
        .char_indices()
        .nth(usize::try_from(cursor).unwrap_or(len))
        .map_or(unicode.len(), |(start, _)| start);
    if forwards {
        let part = unicode[at..].graphemes(true).next().unwrap_or("");
        let value = text_slice(ops, text, at, at + part.len());
        Ok((value, cursor + as_index(part.chars().count())))
    } else {
        let part = unicode[..at].graphemes(true).next_back().unwrap_or("");
        let value = text_slice(ops, text, at - part.len(), at);
        Ok((value, cursor - as_index(part.chars().count())))
    }
}

fn as_index(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn text_slice<O: ValueOps>(ops: &mut O, text: &TclText, start: usize, end: usize) -> O::Value {
    // Surrogates and their U+FFFD projection are both three bytes wide.
    ops.new_text(TclText::from_bytes(text.as_bytes()[start..end].to_vec()))
}
