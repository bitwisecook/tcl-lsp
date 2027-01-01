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

//! Portable `string` command logic, generic over [`ValueOps`].
//!
//! Each helper takes already-sliced argument values and returns
//! `Result<O::Value, CmdError>`. All indexing is by **character** (the contract
//! in [`tcl_syntax::value`]), so a byte-oriented runtime conforms via its
//! `ValueOps` impl and these bodies stay correct everywhere.
//!
//! [`dispatch`] covers the portable subcommands shared across both
//! runtimes (`length`/`index`/`range`/`map`/`match`/`replace`/`insert`/
//! `first`/`last`/`trim*`/`wordstart`/`wordend`/`to{upper,lower,title}`/
//! `reverse`/`repeat`/`cat`). It returns `None` for any subcommand a given
//! runtime still implements itself, so a host can fall back to its own
//! body for the few not routed here.
//!
//! Every core that reads an index word takes the numeral grammar it reads
//! it under (`NumberSyntax`): a runtime passes its pinned release's, a
//! folder the target's, so the answer never rests on whatever grammar the
//! thread last installed. `string range abcdefghijkl 010 end` is `ijkl` on
//! tclsh 8.4.20 to 8.6.18 and `kl` from 9.0.4.

use std::rc::Rc;

use tcl_dialect::{CharacterClass, StringCharacterModel, TclVersion};
use tcl_syntax::backslash::runtime_characters;
use tcl_syntax::number::NumberSyntax;
use tcl_syntax::stored_text::StoredText;
use tcl_syntax::text::{TclText, push_codepoint};
use tcl_syntax::value::ValueOps;

use crate::error::CmdError;
use crate::index;
use crate::value_size;

/// `string length str` — the character count.
pub fn length<O: ValueOps>(ops: &mut O, s: &O::Value) -> O::Value {
    let n = ops.char_len(s);
    ops.new_int(i64::try_from(n).unwrap_or(i64::MAX))
}

/// `string bytelength str` (8.4 to 8.6) — the bytes of the string's internal
/// form, Tcl's modified UTF-8, which spells a NUL in two and keeps every
/// character within three (`TCL_UTF_MAX` 3 in those releases).
pub fn bytelength<O: ValueOps>(ops: &mut O, s: &O::Value) -> O::Value {
    let model = ops.string_character_model();
    let n = ops
        .as_character_text(s)
        .codepoints()
        .map(|point| TclText::tcl_byte_width(point, model))
        .sum::<usize>();
    ops.new_int(i64::try_from(n).unwrap_or(i64::MAX))
}

/// Every subcommand `string` has in some release, in the order the `string`
/// ensemble lists them (8.5 on); a release's own are those its registry spec
/// admits.
pub const SUBCOMMANDS: &[&str] = &[
    "bytelength",
    "cat",
    "compare",
    "equal",
    "first",
    "index",
    "insert",
    "is",
    "last",
    "length",
    "map",
    "match",
    "range",
    "repeat",
    "replace",
    "reverse",
    "tolower",
    "totitle",
    "toupper",
    "trim",
    "trimleft",
    "trimright",
    "wordend",
    "wordstart",
];

/// Tcl 8.4's `string` options in `Tcl_StringObjCmd`'s table order, which its
/// error lists them in.
const OPTIONS_8_4: &[&str] = &[
    "bytelength",
    "compare",
    "equal",
    "first",
    "index",
    "is",
    "last",
    "length",
    "map",
    "match",
    "range",
    "repeat",
    "replace",
    "tolower",
    "toupper",
    "totitle",
    "trim",
    "trimleft",
    "trimright",
    "wordend",
    "wordstart",
];

/// The usage error `string` alone raises under `release`: 8.4's
/// `Tcl_StringObjCmd`, 8.5's ensemble, and 8.6's.
#[must_use]
pub fn usage_error(release: TclVersion) -> CmdError {
    CmdError::wrong_args(match release {
        TclVersion::V8_4 => "string option arg ?arg ...?",
        TclVersion::V8_5 => "string subcommand ?argument ...?",
        _ => "string subcommand ?arg ...?",
    })
}

/// The index in `subs`, the release's `string` subcommands in
/// [`SUBCOMMANDS`] order, of the one `word` selects, as `release`'s `string`
/// selects it: 8.4's option table, whose miss is `bad option` or
/// `ambiguous option` and sets no error code, or from 8.5 the ensemble's
/// unique prefix, whose miss is `unknown or ambiguous subcommand` with
/// `TCL LOOKUP SUBCOMMAND`.
///
/// # Errors
/// The release's error for a word that selects no one subcommand.
pub fn select_subcommand<T: AsRef<[u8]>>(
    subs: &[T],
    word: &[u8],
    release: TclVersion,
) -> Result<usize, CmdError> {
    if release == TclVersion::V8_4 {
        let table = crate::prefix::OptionTable::abbreviating("option", OPTIONS_8_4);
        let name = table.index_of_in(word, release)?;
        return subs
            .iter()
            .position(|sub| sub.as_ref() == OPTIONS_8_4[name].as_bytes())
            .ok_or_else(|| CmdError::new(format!("bad option \"{}\"", OPTIONS_8_4[name])));
    }
    crate::ensemble::resolve_subcommand(subs, word, true)
        .ok_or_else(|| crate::ensemble::shipped_subcommand_error("string", subs, word, release))
}

/// `string index str charIndex` — the one-character string at `idx`, or empty
/// when out of range.
pub fn index<O: ValueOps>(
    ops: &mut O,
    s: &O::Value,
    idx: &O::Value,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    index_with_model(ops, s, idx, numbers, StringCharacterModel::UnicodeScalars)
}

pub fn index_with_model<O: ValueOps>(
    ops: &mut O,
    s: &O::Value,
    idx: &O::Value,
    numbers: NumberSyntax,
    model: StringCharacterModel,
) -> Result<O::Value, CmdError> {
    let word = ops.as_str(idx);
    if let Some(stored) = ops.stored_text(s)
        && let Some(length) = stored.char_len(model)
    {
        let i = index::resolve_with(&word, length, numbers)?;
        return Ok(match usize::try_from(i).ok().filter(|&i| i < length) {
            Some(i) => {
                if let StoredText::Bytes(bytes) = stored {
                    let byte = bytes[i];
                    ops.new_byte_array(&[byte])
                } else {
                    let character = stored.slice(i, i + 1);
                    ops.new_text(character)
                }
            }
            None => ops.empty(),
        });
    }
    let text = ops.as_character_text(s);
    let i = index::resolve_with(&word, text.char_len(model), numbers)?;
    match usize::try_from(i).ok().and_then(|i| text.unit_at(model, i)) {
        Some(point) => Ok(unit_value(ops, s, point)),
        None => Ok(ops.empty()),
    }
}

/// The one-character value of `source`'s unit `point`: a byte array of a pure
/// byte array, and otherwise text.
pub fn unit_value<O: ValueOps>(ops: &mut O, source: &O::Value, point: u32) -> O::Value {
    match (u8::try_from(point), ops.pure_bytes(source)) {
        (Ok(byte), Some(_)) => ops.new_byte_array(&[byte]),
        _ => ops.new_text(TclText::from_codepoints([point])),
    }
}

/// `string range str first last` — the inclusive character slice, clamped.
pub fn range<O: ValueOps>(
    ops: &mut O,
    s: &O::Value,
    first: &O::Value,
    last: &O::Value,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    let model = ops.string_character_model();
    let (first, last) = (ops.as_str(first), ops.as_str(last));
    if let Some(stored @ StoredText::Utf8(_)) = ops.stored_text(s)
        && let Some(length) = stored.char_len(model)
    {
        let lo = index::resolve_with(&first, length, numbers)?.max(0);
        let hi = index::resolve_with(&last, length, numbers)?.saturating_add(1);
        let from = usize::try_from(lo).unwrap_or(length);
        let to = usize::try_from(hi).unwrap_or(0).min(length);
        if from >= to {
            return Ok(ops.empty());
        }
        let characters = stored.slice(from, to);
        return Ok(ops.new_characters(characters));
    }
    let text = ops.as_character_text(s);
    let len = text.char_len(model);
    let lo = index::resolve_with(&first, len, numbers)?;
    let hi = index::resolve_with(&last, len, numbers)?;
    Ok(range_value(ops, s, &text, lo, hi))
}

/// The inclusive range of `source`, whose characters are `text`: a byte array
/// of a pure byte array, and otherwise a string.
pub fn range_value<O: ValueOps>(
    ops: &mut O,
    source: &O::Value,
    text: &TclText,
    lo: i64,
    hi: i64,
) -> O::Value {
    let text = range_text(text, ops.string_character_model(), lo, hi);
    if text.as_bytes().is_empty() {
        return ops.empty();
    }
    match ops.pure_bytes(source) {
        Some(_) => new_bytes_of(ops, &text),
        None => ops.new_characters(text),
    }
}

/// A byte array of `text`, whose characters are bytes.
fn new_bytes_of<O: ValueOps>(ops: &mut O, text: &TclText) -> O::Value {
    let bytes: Vec<u8> = text
        .index_units(StringCharacterModel::UnicodeScalars)
        .into_iter()
        .filter_map(|unit| u8::try_from(unit).ok())
        .collect();
    ops.new_byte_array(&bytes)
}

/// The text of a value C reads by character whatever type it holds: through
/// 8.6 a search or a splice makes a byte array a string.
fn string_text<O: ValueOps>(ops: &mut O, value: &O::Value) -> TclText {
    if ops.string_character_model() != StringCharacterModel::UnicodeScalars {
        ops.as_chars(value);
    }
    ops.as_character_text(value)
}

/// The clamped inclusive range `lo..=hi` of `text`'s units under `model`.
#[must_use]
pub fn range_text(text: &TclText, model: StringCharacterModel, lo: i64, hi: i64) -> TclText {
    let lo = usize::try_from(lo.max(0)).unwrap_or(usize::MAX);
    let end = usize::try_from(hi).map_or(0, |hi| hi.saturating_add(1));
    text.unit_range(model, lo, end)
}

/// `string reverse str`.
pub fn reverse<O: ValueOps>(ops: &mut O, s: &O::Value) -> O::Value {
    let model = ops.string_character_model();
    if let Some(text) = reverse_byte_units(ops.as_character_text(s).as_bytes(), model) {
        return ops.new_characters(text);
    }
    if let Some(bytes) = ops.pure_bytes(s) {
        let reversed: Vec<u8> = bytes.iter().rev().copied().collect();
        return ops.new_byte_array(&reversed);
    }
    let mut points: Vec<u32> = ops.as_character_text(s).codepoints().collect();
    points.reverse();
    ops.new_characters(TclText::from_codepoints(points))
}

/// `string reverse` under 8.5, which reverses a supplementary character's
/// four bytes as characters of their own (#2177). `None` where the release
/// reverses whole characters.
#[must_use]
pub fn reverse_byte_units(bytes: &[u8], model: StringCharacterModel) -> Option<TclText> {
    if model != StringCharacterModel::BmpCharsElseUtf8Bytes || bytes.is_ascii() {
        return None;
    }
    let mut units = TclText::from_bytes(bytes.to_vec()).index_units(model);
    units.reverse();
    Some(TclText::from_codepoints(units))
}

/// `string repeat str count` with its count read by the runtime.
///
/// # Errors
/// Returns the count conversion error or the error from [`repeat_count`].
pub fn repeat<O: ValueOps>(
    ops: &mut O,
    s: &O::Value,
    count: &O::Value,
) -> Result<O::Value, CmdError> {
    let count = ops.as_int(count)?;
    repeat_count(ops, s, count)
}

/// Repeat a value by its resolved count, with the result size put to the
/// allocator before anything is written.
///
/// The bound reproduces `TclStringRepeat`'s order of business (tclsh 9.0.4
/// `generic/tclStringObj.c`), which matters because the three checks disagree
/// about the same input:
///
/// 1. a zero-length string is *any* count's own answer — `string repeat {}
///    9223372036854775807` is the empty string, not an error, because C returns
///    before it ever looks at `count`;
/// 2. `count > TCL_SIZE_MAX - 1` is `max size for a Tcl value (…) exceeded`;
/// 3. anything else that will not fit is `string size overflow: unable to alloc
///    N bytes`, where `N` is `count * length` computed in `Tcl_Size` and
///    therefore **wrapping** — tclsh 9.0.4 really does report `string repeat ab
///    5000000000000000000` as `unable to alloc -8446744073709551616 bytes`, so
///    the byte count here wraps too rather than reporting the true product.
///
/// C leaves that product unchecked (`TODO - overflow check`), so one that
/// wraps to a size it can allocate panics filling it (`string repeat abc
/// 6148914691236517206`, two bytes, on 9.0.5 and 9.1.0); that is refused here
/// as a count past the widest size is.
///
/// `length` is the **byte** length of the string rep, matching C's non-unichar
/// branch: tclsh 9.0.4 reports `string repeat \u00e9 100000000000` as
/// `200000000000 bytes`, two per character, not one.
///
/// # Errors
/// Returns an error when the result exceeds the value size or allocation
/// limits.
pub fn repeat_count<O: ValueOps>(ops: &mut O, s: &O::Value, n: i64) -> Result<O::Value, CmdError> {
    // One copy is the value itself (`StringReptCmd`).
    if n == 1 {
        return Ok(s.clone());
    }
    if n <= 0 {
        return Ok(ops.empty());
    }
    let array = (ops.string_character_model() == StringCharacterModel::UnicodeScalars)
        .then(|| ops.pure_bytes(s))
        .flatten();
    let text = array.is_none().then(|| ops.as_text(s));
    let src = array
        .as_deref()
        .or(text.as_ref().map(TclText::as_bytes))
        .unwrap_or_default();
    let len = i64::try_from(src.len()).unwrap_or(i64::MAX);
    if len == 0 {
        return Ok(ops.empty());
    }
    let max_size = || {
        CmdError::with_error_code(
            format!("max size for a Tcl value ({} bytes) exceeded", i64::MAX),
            "TCL MEMORY",
        )
    };
    if n > i64::MAX - 1 {
        return Err(max_size());
    }
    let total = n.wrapping_mul(len);
    let overflow = || {
        CmdError::with_error_code(
            format!("string size overflow: unable to alloc {total} bytes"),
            "TCL MEMORY",
        )
    };
    if total >= 0 && n.checked_mul(len).is_none() {
        return Err(max_size());
    }
    // C has no fixed ceiling here: `TclStringRepeat` *attempts* the allocation
    // and reports `string size overflow` only when the allocator refuses, so
    // its real limit is the host's memory — tclsh 9.0.4 builds `string repeat
    // ab 2000000000` (4 GB) on a large enough box. Ask the allocator the same
    // question rather than picking a cap of our own, which would turn away a
    // script C serves; `try_reserve_exact` turns the refusal into an error the
    // two embedding runtimes can report instead of an abort they cannot
    // recover from (the unbounded `str::repeat` this replaces aborted the
    // process with `memory allocation of 200000000000 bytes failed`).
    let capacity = usize::try_from(total).map_err(|_| overflow())?;
    repeated(ops, src, array.is_some(), n, capacity, overflow)
}

/// `string repeat` as `release` runs it: [`repeat`] from 9.0. Before it
/// `StringReptCmd` reads the count as a C `int` ([`index::read_c_int`]) and
/// refuses a result past `INT_MAX` bytes before allocating it, as 8.4's
/// `string size overflow, must be less than 2147483647` and from 8.5 as
/// `result exceeds max size for a Tcl value (2147483647 bytes)` (`TCL
/// MEMORY` from 8.6), measured on tclsh 8.4.20, 8.5.19 and 8.6.18. The pinned
/// 8.4.20 build compiles that check away, as its signed product is undefined
/// on overflow, and dies on the wrapped allocation; this gives the refusal
/// the check was written to give.
///
/// # Errors
/// The count's refusal, a result past `INT_MAX` bytes, or the allocator's
/// refusal ([`unallocated_before_9`]).
pub fn repeat_in<O: ValueOps>(
    ops: &mut O,
    s: &O::Value,
    count: &O::Value,
    release: TclVersion,
) -> Result<O::Value, CmdError> {
    if release >= TclVersion::V9_0 {
        return repeat(ops, s, count);
    }
    let n = index::read_c_int(ops, count, release)?;
    if n == 1 {
        return Ok(s.clone());
    }
    if n < 1 {
        return Ok(ops.empty());
    }
    let text = ops.as_text(s);
    let src = text.as_bytes();
    if src.is_empty() {
        return Ok(ops.empty());
    }
    let len = i32::try_from(src.len()).unwrap_or(i32::MAX);
    if n > i32::MAX / len {
        return Err(if release == TclVersion::V8_4 {
            CmdError::new(format!(
                "string size overflow, must be less than {}",
                i32::MAX
            ))
        } else {
            CmdError::with_error_code(
                format!(
                    "result exceeds max size for a Tcl value ({} bytes)",
                    i32::MAX
                ),
                "TCL MEMORY",
            )
        });
    }
    let total = n * len;
    let capacity = usize::try_from(total).unwrap_or(usize::MAX);
    repeated(ops, src, false, i64::from(n), capacity, || {
        unallocated_before_9(total, release)
    })
}

/// How a release before 9.0 refuses the `total` bytes of a repeat the
/// allocator turns down: 8.5's and 8.6's `string size overflow, out of memory
/// allocating N bytes`, `N` being C's `int` `total + 1` printed `%u` from a
/// `long` (so `INT_MAX` bytes read 18446744071562067968), and as 8.4's
/// allocator panics, `unable to alloc N bytes`.
fn unallocated_before_9(total: i32, release: TclVersion) -> CmdError {
    if release == TclVersion::V8_4 {
        return CmdError::new(format!("unable to alloc {} bytes", i64::from(total) + 1));
    }
    let bytes = i64::from(total.wrapping_add(1)).cast_unsigned();
    CmdError::with_error_code(
        format!("string size overflow, out of memory allocating {bytes} bytes"),
        "TCL MEMORY",
    )
}

/// `times` copies of `src`, a byte array's bytes or Tcl text, in one value of
/// `capacity` bytes, charged to the
/// value-size limit and asked of the allocator before anything is written;
/// `refusal` answers the allocator's refusal.
fn repeated<O: ValueOps>(
    ops: &mut O,
    src: &[u8],
    is_array: bool,
    times: i64,
    capacity: usize,
    refusal: impl FnOnce() -> CmdError,
) -> Result<O::Value, CmdError> {
    value_size::charge(ops, |_, _| capacity as u64)?;
    let mut out = Vec::new();
    out.try_reserve_exact(capacity).map_err(|_| refusal())?;
    for _ in 0..times {
        out.extend_from_slice(src);
    }
    if is_array {
        return Ok(ops.new_byte_array(&out));
    }
    let text = TclText::from_bytes(out);
    if ops.string_character_model() == StringCharacterModel::UnicodeScalars {
        return Ok(ops.new_characters(text));
    }
    Ok(ops.new_text(text))
}

/// The result form of [`compare`].
#[derive(Clone, Copy)]
pub enum CompareMode {
    /// `string equal` returns a Tcl boolean.
    Equal,
    /// `string compare` returns `-1`, `0`, or `1`.
    Compare,
}

/// `string equal`/`string compare` with `?-nocase? ?-length int?`.
///
/// Option order and prefix acceptance match Tcl's `StringCmpOpts`; integer
/// conversion is delegated to [`ValueOps::string_compare_length`] so each
/// target preserves its value-tower-specific diagnostic.
pub fn compare<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    mode: CompareMode,
) -> Result<O::Value, CmdError> {
    let name = match mode {
        CompareMode::Equal => "equal",
        CompareMode::Compare => "compare",
    };
    let usage = format!("string {name} ?-nocase? ?-length int? string1 string2");
    if !(2..=5).contains(&args.len()) {
        return Err(CmdError::wrong_args(&usage));
    }

    // A deliberate non-`OptionTable` site: C's `StringCmpOpts`
    // hand-rolls `strncmp(…, length > 1)` instead of calling
    // `Tcl_GetIndexFromObj`, so `""` and a lone `-` are `bad`, never
    // `ambiguous`, and a one-character word never abbreviates. Routing this
    // through the shared matcher would change all three verdicts.
    //
    // tclsh 8.6.16 / 9.0.4:
    //   string compare "" a b  -> bad option "": must be -nocase or -length
    //   string compare -  a b  -> bad option "-": must be -nocase or -length
    //   string compare -n a A  -> 0
    let mut nocase = false;
    let mut length = None;
    let mut i = 0;
    let option_end = args.len() - 2;
    while i < option_end {
        let option = ops.as_str(&args[i]);
        if option.len() > 1 && "-nocase".starts_with(&*option) {
            nocase = true;
            i += 1;
        } else if option.len() > 1 && "-length".starts_with(&*option) {
            if i + 1 >= option_end {
                return Err(CmdError::wrong_args(&usage));
            }
            length = ops.string_compare_length(&args[i + 1])?;
            i += 2;
        } else {
            return Err(CmdError::new(format!(
                "bad option \"{option}\": must be -nocase or -length"
            )));
        }
    }

    let ordering = if length == Some(0) {
        core::cmp::Ordering::Equal
    } else {
        let model = ops.string_character_model();
        let left = ops.as_text(&args[i]);
        let right = ops.as_text(&args[i + 1]);
        compare_text(&left, &right, model, nocase, length)
    };
    Ok(match mode {
        CompareMode::Equal => ops.new_bool(ordering.is_eq()),
        CompareMode::Compare => ops.new_int(match ordering {
            core::cmp::Ordering::Less => -1,
            core::cmp::Ordering::Equal => 0,
            core::cmp::Ordering::Greater => 1,
        }),
    })
}

/// Compare text in the release's addressed units, optionally limited to a
/// prefix. Case-insensitive comparison uses one simple mapping per unit.
#[must_use]
pub fn compare_text(
    left: &TclText,
    right: &TclText,
    model: StringCharacterModel,
    nocase: bool,
    length: Option<usize>,
) -> core::cmp::Ordering {
    let limit = length.unwrap_or(usize::MAX);
    if !nocase && left.as_bytes().is_ascii() && right.as_bytes().is_ascii() {
        let left = left.as_bytes();
        let right = right.as_bytes();
        return left[..left.len().min(limit)].cmp(&right[..right.len().min(limit)]);
    }
    let fold = |unit| {
        if nocase {
            char::from_u32(unit).map_or(unit, |c| u32::from(fold_lower(c)))
        } else {
            unit
        }
    };
    left.indexed_units(model)
        .take(limit)
        .map(fold)
        .cmp(right.indexed_units(model).take(limit).map(fold))
}

/// Which case conversion [`case_convert`] performs.
#[derive(Clone, Copy)]
pub enum CaseMode {
    /// `string toupper`.
    Upper,
    /// `string tolower`.
    Lower,
    /// `string totitle` — first char of the range uppercased, rest lowercased.
    Title,
}

/// `string toupper`/`tolower`/`totitle string ?first? ?last?` — convert the case
/// of the characters in `[first, last]` (default the whole string; with only
/// `first`, that single character), leaving the rest unchanged.
pub fn case_convert<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    mode: CaseMode,
    usage: &str,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    let (s, first_spec, last_spec) = match args {
        [s] => (s, None, None),
        [s, f] => (s, Some(f), None),
        [s, f, l] => (s, Some(f), Some(l)),
        _ => return Err(CmdError::wrong_args(usage)),
    };
    // C reads and writes plain strings here, so the word keeps its type.
    let units = ops.as_text(s).index_units(ops.string_character_model());
    let len = units.len();
    if len == 0 {
        return Ok(ops.empty());
    }
    let first = match first_spec {
        None => 0,
        Some(f) => index::resolve_with(&ops.as_str(f), len, numbers)?.max(0),
    };
    let last = match last_spec {
        Some(l) => index::resolve_with(&ops.as_str(l), len, numbers)?,
        None if first_spec.is_some() => first,
        None => i64::try_from(len).unwrap_or(i64::MAX) - 1,
    };
    let bounds = |at: i64| usize::try_from(at).unwrap_or(0).min(len);
    let start = bounds(first);
    let end = bounds(last.saturating_add(1)).max(start);
    let converted = map_case(units[start..end].iter().copied(), mode);
    let out = units[..start]
        .iter()
        .copied()
        .chain(converted.codepoints())
        .chain(units[end..].iter().copied());
    let out = TclText::from_codepoints(out);
    Ok(ops.new_text(out))
}

/// The case of a whole string, read in `model`'s characters.
#[must_use]
pub fn convert_text(text: &TclText, model: StringCharacterModel, mode: CaseMode) -> TclText {
    map_case(text.indexed_units(model), mode)
}

/// Map the characters `units` spell.
///
/// Per-character *simple* mapping throughout ([`simple_upper`] &co), the way
/// C's `Tcl_UtfTo{Upper,Lower,Title}` do it: `string toupper ß` is `ß`, not
/// `SS`. `string totitle`'s first character uses the Unicode *titlecase*
/// mapping (`Tcl_UniCharToTitle`), which differs from uppercase only for the
/// Latin DŽ/LJ/NJ/DZ digraphs (string-17.7), and its remaining characters go
/// through `Tcl_UtfToTitle`'s lowercase-with-Georgian-exception rule.
fn map_case(units: impl IntoIterator<Item = u32>, mode: CaseMode) -> TclText {
    let text = TclText::from_codepoints(units);
    TclText::from_codepoints(text.codepoints().enumerate().map(|(at, point)| {
        char::from_u32(point).map_or(point, |c| {
            u32::from(match mode {
                CaseMode::Upper => simple_upper(c),
                CaseMode::Lower => simple_lower(c),
                CaseMode::Title if at == 0 => simple_title(c),
                CaseMode::Title => simple_title_rest(c),
            })
        })
    }))
}

/// C's `Tcl_UtfTo{Upper,Lower,Title}` length guard: the mapped character
/// replaces the original only when its UTF-8 encoding is no longer than the
/// original's — "only copy the upper case char to dst if its size is <= the
/// original char" (`tclUtf.c:1334-1346`, and the same test in the lower/title
/// loops). It keeps e.g. `ɐ` (U+0250, 2 bytes) unchanged rather than mapping it
/// to `Ɐ` (U+2C6F, 3 bytes).
fn fit(orig: char, mapped: char) -> char {
    if orig.len_utf8() < mapped.len_utf8() {
        orig
    } else {
        mapped
    }
}

/// `string toupper` of one character: the running release's
/// `Tcl_UniCharToUpper`.
#[must_use]
pub fn simple_upper(c: char) -> char {
    fit(c, runtime_characters().to_upper(c))
}

/// `string tolower` of one character: the running release's
/// `Tcl_UniCharToLower`.
#[must_use]
pub fn simple_lower(c: char) -> char {
    fit(c, fold_lower(c))
}

/// The `-nocase` fold of one character. A comparison folds with
/// `Tcl_UniCharToLower` itself, so the result may take more bytes.
#[must_use]
pub fn fold_lower(c: char) -> char {
    if c.is_ascii() {
        c.to_ascii_lowercase()
    } else {
        runtime_characters().to_lower(c)
    }
}

/// The character at byte offset `i` of `bytes`, with its encoded length — one
/// `TclUtfToUCS4` step.
///
/// A byte that does not begin a well-formed UTF-8 sequence yields that byte's
/// own value as the character and advances one, as C does, so a key that is not
/// valid UTF-8 still walks (byte by byte) instead of derailing the caller.
pub(crate) fn utf8_char_at(bytes: &[u8], i: usize) -> Option<(char, usize)> {
    let b0 = *bytes.get(i)?;
    let len = match b0 {
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        // ASCII, a stray continuation byte, or an invalid lead byte: one byte,
        // valued as itself.
        _ => return Some((char::from(b0), 1)),
    };
    match bytes.get(i..i + len).map(core::str::from_utf8) {
        Some(Ok(s)) => s.chars().next().map(|c| (c, len)),
        _ => Some((char::from(b0), 1)),
    }
}

/// The `-nocase` fold of a whole UTF-8 string: every character through
/// [`fold_lower`], re-encoded.
///
/// This is the byte-shaped face of the crate's *one* case fold, for the
/// comparison cores that carry their keys as bytes ([`crate::sort`],
/// [`crate::lsearch`], [`crate::switch`]) rather than as `char`s.
///
/// Folding then comparing the *encodings* is the same verdict as C's
/// `TclUtfCasecmp`, which walks characters and compares
/// `Tcl_UniCharToLower(c1) - Tcl_UniCharToLower(c2)`: UTF-8 is order-preserving,
/// so byte-lexicographic order over folded UTF-8 is code-point order over folded
/// characters.
#[must_use]
pub fn fold_lower_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut buf = [0u8; 4];
    let mut i = 0;
    while let Some((c, len)) = utf8_char_at(bytes, i) {
        out.extend_from_slice(fold_lower(c).encode_utf8(&mut buf).as_bytes());
        i += len;
    }
    out
}

/// How many bytes at the start of `text` match `prefix` character for
/// character under the `-nocase` fold ([`fold_lower`]).
#[must_use]
pub fn fold_prefix_len(text: &[u8], prefix: &[u8]) -> Option<usize> {
    let (mut at, mut i) = (0, 0);
    while let Some((want, step)) = utf8_char_at(prefix, i) {
        let (c, len) = utf8_char_at(text, at)?;
        if fold_lower(c) != fold_lower(want) {
            return None;
        }
        i += step;
        at += len;
    }
    Some(at)
}

/// `string totitle` of the first character: the running release's
/// `Tcl_UniCharToTitle`.
#[must_use]
pub fn simple_title(c: char) -> char {
    fit(c, runtime_characters().to_title(c))
}

/// `Tcl_UtfToTitle`'s mapping for the characters *after* the first: lowercase,
/// except the Georgian Mtavruli block (U+1C90..U+1CBF), which C deliberately
/// leaves alone — "Special exception for Georgian Asomtavruli chars, no
/// titlecase" (`tclUtf.c:1452-1456`).
#[must_use]
pub fn simple_title_rest(c: char) -> char {
    if ('\u{1C90}'..='\u{1CBF}').contains(&c) {
        c
    } else {
        simple_lower(c)
    }
}

/// `string replace string first last ?newstring?` — remove the characters in
/// `[first, last]` (inclusive), optionally inserting `newstring`. An empty or
/// inverted range leaves the string unchanged.
pub fn replace<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    replace_value(ops, args, false, |word, len| {
        index::resolve_with(word, len, numbers)
    })
}

/// The bytecode form returns the replacement itself for a whole-value write
/// and reads a partial replacement by character in Tcl 8.
pub fn replace_compiled<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    release: TclVersion,
) -> Result<O::Value, CmdError> {
    replace_in(ops, args, release, true)
}

fn replace_in<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    release: TclVersion,
    compiled: bool,
) -> Result<O::Value, CmdError> {
    replace_value(ops, args, compiled, |word, len| {
        index::read_under(word, len, release)
            .on_this_host()
            .ok_or_else(|| index::bad_index_under(word, release))
    })
}

/// Select the half-open character span a replacement changes.
/// A negative first index can insert into an empty subject.
#[must_use]
pub fn replacement_span(first: i64, last: i64, len: usize) -> Option<core::ops::Range<usize>> {
    let end = i64::try_from(len).unwrap_or(i64::MAX) - 1;
    if last < 0 || first > end || last < first {
        return None;
    }
    let start = usize::try_from(first.max(0)).ok()?;
    let stop = usize::try_from(last.min(end) + 1).ok()?;
    Some(start..stop)
}

fn replace_value<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    compiled: bool,
    resolve: impl Fn(&str, usize) -> Result<i64, CmdError>,
) -> Result<O::Value, CmdError> {
    let ([subject, first, last] | [subject, first, last, _]) = args else {
        return Err(CmdError::wrong_args(
            "string replace string first last ?string?",
        ));
    };
    let model = ops.string_character_model();
    let text = ops.as_counted_text(subject);
    let ascii = text.as_utf8().filter(|text| text.is_ascii());
    let units = ascii.is_none().then(|| text.index_units(model));
    let len = units
        .as_ref()
        .map_or_else(|| ascii.unwrap_or_default().len(), Vec::len);
    let first = resolve(&ops.as_str(first), len)?;
    let last = resolve(&ops.as_str(last), len)?;
    let Some(span) = replacement_span(first, last, len) else {
        return Ok(subject.clone());
    };
    let replacement = args.get(3);
    if compiled && span.start == 0 && span.end == len {
        return Ok(replacement.map_or_else(|| ops.empty(), Clone::clone));
    }
    let bytes = ops.pure_bytes(subject);
    let replacement_bytes = match replacement {
        Some(value) => ops.pure_bytes(value),
        None => Some(Rc::from(&b""[..])),
    };
    if model == StringCharacterModel::UnicodeScalars
        && let (Some(bytes), Some(replacement)) = (bytes, replacement_bytes)
    {
        let spliced = [&bytes[..span.start], &replacement, &bytes[span.end..]].concat();
        return Ok(ops.new_byte_array(&spliced));
    }
    ops.as_chars(subject);
    let replacement = replacement.map_or_else(
        || TclText::from(""),
        |value| {
            if compiled
                && model != StringCharacterModel::UnicodeScalars
                && ops.pure_bytes(value).is_none()
            {
                ops.as_character_text(value)
            } else {
                ops.as_text(value)
            }
        },
    );
    let (lo, hi) = (span.start, span.end);
    let result = if let Some(ascii) = ascii {
        if let Some(replacement) = replacement.as_utf8().filter(|text| text.is_ascii()) {
            return Ok(ops.new_characters(TclText::utf8(format!(
                "{}{replacement}{}",
                &ascii[..lo],
                &ascii[hi..]
            ))));
        }
        let bytes = ascii.as_bytes();
        splice_units(
            bytes[..lo].iter().copied().map(u32::from),
            &replacement,
            bytes[hi..].iter().copied().map(u32::from),
            model,
        )
    } else {
        let units = units.as_deref().unwrap_or_default();
        splice_units(
            units[..lo].iter().copied(),
            &replacement,
            units[hi..].iter().copied(),
            model,
        )
    };
    Ok(ops.new_characters(result))
}

fn splice_units(
    prefix: impl Iterator<Item = u32>,
    replacement: &TclText,
    suffix: impl Iterator<Item = u32>,
    model: StringCharacterModel,
) -> TclText {
    TclText::from_codepoints(prefix.chain(replacement.indexed_units(model)).chain(suffix))
}

/// `string insert string index insertString` — insert `insertString` before the
/// character at `index`. `end` denotes the position *after* the last character
/// (so it appends); the index resolves against `len + 1`.
pub fn insert<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    let [s, idx, ins] = args else {
        return Err(CmdError::wrong_args(
            "string insert string index insertString",
        ));
    };
    let points: Vec<u32> = ops.as_text(s).codepoints().collect();
    let len = points.len();
    let at = index::resolve_with(&ops.as_str(idx), len + 1, numbers)?;
    let at = if at < 0 {
        0
    } else {
        usize::try_from(at).unwrap_or(len).min(len)
    };
    let inserted = ops.as_text(ins);
    let points = points[..at]
        .iter()
        .copied()
        .chain(inserted.codepoints())
        .chain(points[at..].iter().copied());
    Ok(ops.new_text(TclText::from_codepoints(points)))
}

/// `string cat ?arg ...?` — concatenate the string reps of all arguments.
///
/// # Errors
/// The value-size limit, when the concatenation would be over it.
pub fn cat<O: ValueOps>(ops: &mut O, args: &[O::Value]) -> Result<O::Value, CmdError> {
    // One word is the value itself (`StringCatCmd`).
    if let [only] = args {
        return Ok(only.clone());
    }
    value_size::charge(ops, |ops, cap| value_size::joined(ops, args, 0, cap))?;
    // Byte arrays make a byte array, whatever empty strings are among them.
    let parts: Vec<Option<Rc<[u8]>>> = args.iter().map(|arg| ops.pure_bytes(arg)).collect();
    let binary = parts.iter().any(Option::is_some)
        && args
            .iter()
            .zip(&parts)
            .all(|(arg, part)| part.is_some() || ops.as_text(arg).as_bytes().is_empty());
    if binary {
        let bytes: Vec<Rc<[u8]>> = parts.into_iter().flatten().collect();
        return Ok(ops.new_byte_array(&bytes.concat()));
    }
    let mut out = Vec::new();
    for arg in args {
        out.extend_from_slice(ops.as_text(arg).as_bytes());
    }
    let text = TclText::from_bytes(out);
    // Tcl 8.6 compiles the command to bytecode that builds an untyped value.
    if ops.string_character_model() == StringCharacterModel::UnicodeScalars {
        Ok(ops.new_characters(text))
    } else {
        Ok(ops.new_text(text))
    }
}

/// The characters `string trim` strips without a set of its own: from 8.6
/// every Unicode space character plus NUL (`tclDefaultTrimSet`, TIP #413),
/// which the compiled trim pushes.
#[must_use]
pub const fn default_trim_set(release: TclVersion) -> &'static str {
    match release {
        TclVersion::V8_4 | TclVersion::V8_5 => " \t\n\r",
        TclVersion::V8_6 | TclVersion::V9_0 | TclVersion::V9_1 => {
            "\t\n\u{b}\u{c}\r \0\u{85}\u{a0}\u{1680}\u{180e}\u{2000}\u{2001}\u{2002}\u{2003}\
             \u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{200b}\u{2028}\u{2029}\
             \u{202f}\u{205f}\u{2060}\u{3000}\u{feff}"
        }
    }
}

/// [`default_trim_set`] of the release this thread's runtime emulates.
#[must_use]
pub fn runtime_trim_set() -> &'static str {
    default_trim_set(tcl_syntax::number::runtime_release().unwrap_or(TclVersion::V9_1))
}

/// `string trim`/`trimleft`/`trimright` — strip `chars` (default
/// [`runtime_trim_set`]) from the requested ends.
pub fn trim<O: ValueOps>(
    ops: &mut O,
    s: &O::Value,
    chars: Option<&O::Value>,
    left: bool,
    right: bool,
) -> O::Value {
    let text = ops.as_text(s);
    let custom = chars.map(|chars| ops.as_text(chars));
    let set = custom
        .as_ref()
        .map_or(Some(runtime_trim_set()), TclText::as_utf8);
    if let (Some(string), Some(set)) = (text.as_utf8(), set) {
        let pred = |c: char| set.contains(c);
        let trimmed = match (left, right) {
            (true, true) => string.trim_matches(pred),
            (true, false) => string.trim_start_matches(pred),
            (false, true) => string.trim_end_matches(pred),
            (false, false) => string,
        };
        return ops.new_string(trimmed.to_string());
    }
    let set: Vec<u32> = custom.map_or_else(
        || runtime_trim_set().chars().map(u32::from).collect(),
        |set| set.codepoints().collect(),
    );
    let mut points: Vec<u32> = text.codepoints().collect();
    if right {
        while points.last().is_some_and(|point| set.contains(point)) {
            points.pop();
        }
    }
    let kept = points
        .iter()
        .position(|point| !left || !set.contains(point));
    ops.new_text(TclText::from_codepoints(
        points.split_off(kept.unwrap_or(points.len())),
    ))
}

/// `string first needleString haystackString ?startIndex?`.
pub fn first<O: ValueOps>(
    ops: &mut O,
    needle: &O::Value,
    haystack: &O::Value,
    start: Option<&O::Value>,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    search_value(ops, needle, haystack, start, false, |spec, len| {
        index::resolve_with(spec, len, numbers)
    })
}

/// `string last needleString haystackString ?lastIndex?`.
pub fn last<O: ValueOps>(
    ops: &mut O,
    needle: &O::Value,
    haystack: &O::Value,
    last: Option<&O::Value>,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    search_value(ops, needle, haystack, last, true, |spec, len| {
        index::resolve_with(spec, len, numbers)
    })
}

/// `string first`/`string last` with no bound, as `INST_STR_FIND` and
/// `INST_STR_FIND_LAST` run them.
pub fn find<O: ValueOps>(
    ops: &mut O,
    needle: &O::Value,
    haystack: &O::Value,
    last: bool,
) -> O::Value {
    match search_value(ops, needle, haystack, None, last, |_, _| Ok(0)) {
        Ok(index) => index,
        Err(_) => ops.new_int(-1),
    }
}

fn search_value<O: ValueOps>(
    ops: &mut O,
    needle: &O::Value,
    hay: &O::Value,
    bound: Option<&O::Value>,
    last: bool,
    resolve: impl FnOnce(&str, usize) -> Result<i64, CmdError>,
) -> Result<O::Value, CmdError> {
    let model = ops.string_character_model();
    let scalars = model == StringCharacterModel::UnicodeScalars;
    // Tcl 9 counts the haystack for a bound alone, answers an empty needle
    // without reading it further, and searches two byte arrays as they are.
    let counted = if scalars {
        bound.map(|_| ops.as_counted_text(hay))
    } else {
        Some(string_text(ops, hay))
    };
    let bound = bound
        .zip(counted.as_ref())
        .map(|(value, hay)| resolve(&ops.as_str(value), hay.char_len(model)))
        .transpose()?;
    let needle_text = if scalars {
        ops.as_counted_text(needle)
    } else {
        string_text(ops, needle)
    };
    if needle_text.as_bytes().is_empty() {
        return Ok(ops.new_int(-1));
    }
    if ops.pure_bytes(needle).is_none() || ops.pure_bytes(hay).is_none() {
        ops.as_chars(needle);
        ops.as_chars(hay);
    }
    let hay_text = match counted {
        Some(text) => text,
        None => ops.as_character_text(hay),
    };
    Ok(ops.new_int(search_text(&hay_text, &needle_text, bound, model, last)))
}

/// Search in the indexed units of the release. A last-index bound is an
/// inclusive limit on the end of the match. Empty needles never match.
#[must_use]
pub fn search_text(
    hay: &TclText,
    needle: &TclText,
    bound: Option<i64>,
    model: StringCharacterModel,
    last: bool,
) -> i64 {
    if needle.as_bytes().is_empty() || hay.as_bytes().is_empty() {
        return -1;
    }
    if let (Some(hay), Some(needle)) = (hay.as_utf8(), needle.as_utf8()) {
        // An ASCII needle cannot match part of a supplementary character.
        // With no bound, only the prefix up to the match needs counting.
        let compatible = model == StringCharacterModel::UnicodeScalars
            || (bound.is_none()
                && (model == StringCharacterModel::Utf16CodeUnits || needle.is_ascii()))
            || (needle.is_ascii() && hay.is_ascii());
        if compatible {
            return search_utf8(hay, needle, bound, model, last);
        }
    }
    let mut needle = needle.index_units(model);
    let result = if last {
        let limit = search_limit(bound.unwrap_or(i64::MAX).saturating_add(1));
        let window: Vec<_> = hay.indexed_units(model).take(limit).collect();
        if needle.len() > window.len() {
            return -1;
        }
        needle.reverse();
        linear_search(window.iter().rev().copied(), &needle)
            .map(|reversed| window.len() - reversed - needle.len())
    } else {
        let start = search_limit(bound.unwrap_or(0));
        linear_search(hay.indexed_units(model).skip(start), &needle).map(|index| start + index)
    };
    result.map_or(-1, |index| i64::try_from(index).unwrap_or(i64::MAX))
}

fn search_limit(index: i64) -> usize {
    usize::try_from(index.max(0)).unwrap_or(usize::MAX)
}

fn search_utf8(
    hay: &str,
    needle: &str,
    bound: Option<i64>,
    model: StringCharacterModel,
    last: bool,
) -> i64 {
    let range = bound.map_or(0..hay.len(), |bound| {
        let at = search_limit(if last { bound.saturating_add(1) } else { bound });
        let byte_limit = at.min(hay.len());
        let byte = if hay.as_bytes()[..byte_limit].is_ascii() {
            byte_limit
        } else {
            hay.char_indices()
                .nth(at)
                .map_or(hay.len(), |(byte, _)| byte)
        };
        if last { 0..byte } else { byte..hay.len() }
    });
    let offset = range.start;
    let window = &hay[range];
    let result = if last {
        window.rfind(needle)
    } else {
        window.find(needle)
    };
    result.map_or(-1, |index| {
        let prefix = &hay[..offset + index];
        let units = if prefix.is_ascii() {
            prefix.len()
        } else {
            model.count(prefix)
        };
        i64::try_from(units).unwrap_or(i64::MAX)
    })
}

/// Knuth–Morris–Pratt over addressable units. Reversed iteration makes the
/// same routine stop at the rightmost match for `string last`.
fn linear_search(mut hay: impl Iterator<Item = u32>, pattern: &[u32]) -> Option<usize> {
    if let [unit] = pattern {
        return hay.position(|candidate| candidate == *unit);
    }
    let mut prefixes = vec![0; pattern.len()];
    for i in 1..pattern.len() {
        prefixes[i] = step_prefix(pattern, &prefixes, prefixes[i - 1], pattern[i]);
    }
    let mut matched = 0;
    for (index, unit) in hay.enumerate() {
        matched = step_prefix(pattern, &prefixes, matched, unit);
        if matched == pattern.len() {
            return Some(index + 1 - matched);
        }
    }
    None
}

fn step_prefix(pattern: &[u32], prefixes: &[usize], mut matched: usize, unit: u32) -> usize {
    while matched > 0 && pattern[matched] != unit {
        matched = prefixes[matched - 1];
    }
    matched + usize::from(pattern[matched] == unit)
}

/// `string match ?-nocase? pattern string` — glob match, returning a boolean.
pub fn string_match<O: ValueOps>(ops: &mut O, args: &[O::Value]) -> Result<O::Value, CmdError> {
    let (nocase, pat, s) = match args {
        [p, s] => (false, p, s),
        [opt, p, s] if is_nocase(&ops.as_str(opt)) => (true, p, s),
        // Three arguments whose first is not `-nocase` is a bad option, not a
        // wrong count (C's `StringMatchCmd`): `string match -bogus a b` and
        // `string match -- a a` both report `bad option "…": must be -nocase`
        // (string-11.x), since `--` is not an accepted option here.
        [opt, _, _] => {
            return Err(CmdError::new(format!(
                "bad option \"{}\": must be -nocase",
                ops.as_str(opt)
            )));
        }
        _ => {
            return Err(CmdError::wrong_args(
                "string match ?-nocase? pattern string",
            ));
        }
    };
    // `TclStringMatchObj` reads both by character units where the string has
    // no type or is a string, converting the pattern too, and otherwise as
    // `Tcl_StringCaseMatch` reads the UTF-8.
    let by_units = ops.is_untyped_or_string(s);
    let (pattern, text) = if by_units {
        (ops.as_chars(pat), ops.as_chars(s))
    } else {
        (ops.as_str(pat), ops.as_str(s))
    };
    let read = if by_units {
        tcl_syntax::glob::string_case_match_in
    } else {
        tcl_syntax::glob::utf_case_match_in
    };
    let model = ops.string_character_model();
    Ok(ops.new_bool(read(&pattern, &text, nocase, model)))
}

/// Whether `opt` is `-nocase` or an unambiguous prefix of it (`-n`, `-no`, …).
///
/// Deliberately NOT the shared [`crate::prefix`] matcher: C's
/// `StringMatchCmd`/`StringMapCmd` hand-roll `(length > 1) && strncmp(string,
/// "-nocase", length)` instead of calling `Tcl_GetIndexFromObj`, so a lone
/// `-` is a bad option here (`string match - a b` errors in tclsh) even
/// though the table rule would accept it as a unique prefix of a one-entry
/// table.
fn is_nocase(opt: &str) -> bool {
    opt.len() >= 2 && "-nocase".starts_with(opt)
}

/// `string map ?-nocase? charMap string` — replace substrings per the
/// `key value ...` map, scanning left-to-right and taking the first matching key
/// at each position (advancing past it), else copying one character.
pub fn map<O: ValueOps>(ops: &mut O, args: &[O::Value]) -> Result<O::Value, CmdError> {
    let fold = |points: &[u32]| -> Vec<u32> {
        points
            .iter()
            .map(|&point| char::from_u32(point).map_or(point, |c| u32::from(fold_lower(c))))
            .collect()
    };
    let (nocase, pairs, text) = match args {
        [m, s] => (false, m, s),
        [opt, m, s] if is_nocase(&ops.as_str(opt)) => (true, m, s),
        // Three arguments whose first is not `-nocase` is a bad option, not a
        // wrong count (C's `StringMapCmd`): `string map {a b} abba oops`
        // reports `bad option "a b"` (string-10.2).
        [opt, _, _] => {
            return Err(CmdError::new(format!(
                "bad option \"{}\": must be -nocase",
                ops.as_str(opt)
            )));
        }
        _ => return Err(CmdError::wrong_args("string map ?-nocase? charMap string")),
    };
    let items = ops.list_elements(pairs)?;
    if items.len() % 2 != 0 {
        return Err(CmdError::new("char map list unbalanced"));
    }
    // As `StringMapCmd`: an empty map leaves the value itself, any other reads
    // the string by character, and an empty string stops there; a single pair
    // reads its key by character and its value only where the key could match
    // (non-empty and no longer than the string), while several pairs read
    // every key and value so.
    if items.is_empty() {
        return Ok(text.clone());
    }
    let by_character = |ops: &mut O, value: &O::Value| {
        ops.as_chars(value);
        ops.as_text(value)
    };
    let string = by_character(ops, text);
    let src: Vec<u32> = string.codepoints().collect();
    if src.is_empty() {
        return Ok(ops.empty());
    }
    let mut map: Vec<(Vec<u32>, TclText)> = Vec::with_capacity(items.len() / 2);
    for c in items.as_chunks::<2>().0 {
        let key: Vec<u32> = by_character(ops, &c[0]).codepoints().collect();
        let reads_value = items.len() > 2 || (!key.is_empty() && key.len() <= src.len());
        let value = if reads_value {
            by_character(ops, &c[1])
        } else {
            ops.as_text(&c[1])
        };
        map.push((key, value));
    }

    // Case-insensitive matching folds full Unicode case (like `string equal
    // -nocase` and `tolower`), not just ASCII, and matches/advances by
    // *character* so a key whose case fold changes byte length stays aligned
    // with C's `Tcl_UniCharNcasecmp` over `length2` characters.
    let keys: Vec<(&[u32], Vec<u32>, &[u8])> = map
        .iter()
        .filter(|(from, _)| !from.is_empty())
        .map(|(from, to)| {
            let folded = if nocase { fold(from) } else { Vec::new() };
            (from.as_slice(), folded, to.as_bytes())
        })
        .collect();
    let mut out = Vec::with_capacity(string.as_bytes().len());
    let limit = ops.value_size_limit();
    let mut i = 0;
    'outer: while i < src.len() {
        for (key, folded_key, to) in &keys {
            let klen = key.len();
            if i + klen > src.len() {
                continue;
            }
            let region = &src[i..i + klen];
            let hit = if nocase {
                fold(region) == *folded_key
            } else {
                region == *key
            };
            if hit {
                out.extend_from_slice(to);
                // A short key mapped to a long value multiplies the input, so
                // the limit is charged as the result grows.
                if limit.is_some_and(|limit| out.len() as u64 > limit) {
                    value_size::charge(ops, |_, _| out.len() as u64)?;
                }
                i += klen;
                continue 'outer;
            }
        }
        push_codepoint(&mut out, src[i]);
        i += 1;
    }
    Ok(ops.new_characters(TclText::from_bytes(out)))
}

/// Arity-check (`string ?chars?`) wrapper shared by the three `trim` arms.
fn trim_dispatch<O: ValueOps>(
    ops: &mut O,
    rest: &[O::Value],
    usage: &str,
    left: bool,
    right: bool,
) -> Result<O::Value, CmdError> {
    match rest {
        [s] => Ok(trim(ops, s, None, left, right)),
        [s, c] => Ok(trim(ops, s, Some(c), left, right)),
        _ => Err(CmdError::wrong_args(usage)),
    }
}

/// Dispatch a `string` subcommand whose name `sub` is **already canonical** (the
/// runtime has resolved any unique-prefix abbreviation), with `rest` being the
/// arguments after the subcommand.
///
/// Returns `Some(result)` when the subcommand is handled here, or `None` when it
/// is not handled here — letting the calling runtime fall back to its own
/// implementation. The `Some(Err(..))` case is a genuine command error (arity,
/// bad index, …). Index words are read under `numbers`, the grammar of the
/// release the caller runs or targets.
pub fn dispatch_canon<O: ValueOps>(
    ops: &mut O,
    sub: &str,
    rest: &[O::Value],
    numbers: NumberSyntax,
) -> Option<Result<O::Value, CmdError>> {
    let arity = |n: usize, usage: &str| -> Option<Result<O::Value, CmdError>> {
        if rest.len() == n {
            None
        } else {
            Some(Err(CmdError::wrong_args(usage)))
        }
    };
    match sub {
        "length" => arity(1, "string length string").or_else(|| Some(Ok(length(ops, &rest[0])))),
        "bytelength" => {
            arity(1, "string bytelength string").or_else(|| Some(Ok(bytelength(ops, &rest[0]))))
        }
        "index" => arity(2, "string index string charIndex")
            .or_else(|| Some(index(ops, &rest[0], &rest[1], numbers))),
        "range" => arity(3, "string range string first last")
            .or_else(|| Some(range(ops, &rest[0], &rest[1], &rest[2], numbers))),
        "reverse" => arity(1, "string reverse string").or_else(|| Some(Ok(reverse(ops, &rest[0])))),
        "repeat" => {
            arity(2, "string repeat string count").or_else(|| Some(repeat(ops, &rest[0], &rest[1])))
        }
        "equal" => Some(compare(ops, rest, CompareMode::Equal)),
        "compare" => Some(compare(ops, rest, CompareMode::Compare)),
        "cat" => Some(cat(ops, rest)),
        "match" => Some(string_match(ops, rest)),
        "map" => Some(map(ops, rest)),
        "toupper" => Some(case_convert(
            ops,
            rest,
            CaseMode::Upper,
            "string toupper string ?first? ?last?",
            numbers,
        )),
        "tolower" => Some(case_convert(
            ops,
            rest,
            CaseMode::Lower,
            "string tolower string ?first? ?last?",
            numbers,
        )),
        "totitle" => Some(case_convert(
            ops,
            rest,
            CaseMode::Title,
            "string totitle string ?first? ?last?",
            numbers,
        )),
        "replace" => Some(replace(ops, rest, numbers)),
        "insert" => Some(insert(ops, rest, numbers)),
        "first" => match rest {
            [n, h] => Some(first(ops, n, h, None, numbers)),
            [n, h, s] => Some(first(ops, n, h, Some(s), numbers)),
            _ => Some(Err(CmdError::wrong_args(
                "string first needleString haystackString ?startIndex?",
            ))),
        },
        "last" => match rest {
            [n, h] => Some(last(ops, n, h, None, numbers)),
            [n, h, s] => Some(last(ops, n, h, Some(s), numbers)),
            _ => Some(Err(CmdError::wrong_args(
                "string last needleString haystackString ?lastIndex?",
            ))),
        },
        "trim" => Some(trim_dispatch(
            ops,
            rest,
            "string trim string ?chars?",
            true,
            true,
        )),
        "trimleft" => Some(trim_dispatch(
            ops,
            rest,
            "string trimleft string ?chars?",
            true,
            false,
        )),
        "trimright" => Some(trim_dispatch(
            ops,
            rest,
            "string trimright string ?chars?",
            false,
            true,
        )),
        "wordstart" => arity(2, "string wordstart string index")
            .or_else(|| Some(word_bound(ops, &rest[0], &rest[1], true, numbers))),
        "wordend" => arity(2, "string wordend string index")
            .or_else(|| Some(word_bound(ops, &rest[0], &rest[1], false, numbers))),
        // Not handled here — caller falls back to its own path (`is`, …).
        _ => None,
    }
}

/// `string wordstart|wordend str charIndex` — the bounds of the word containing
/// `charIndex` (`StringStartCmd`/`StringEndCmd`). A "word" is a maximal run of
/// word-characters, or a single non-word character. `start` selects `wordstart`
/// (the index of the word's first char) vs `wordend` (one past its last char).
/// Both address the release's character units (#2177): 8.4 and 8.5 walk a
/// supplementary character's four bytes, 8.6 its two surrogate halves, which
/// are no word characters.
pub fn word_bound<O: ValueOps>(
    ops: &mut O,
    s: &O::Value,
    idx: &O::Value,
    start: bool,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    let model = ops.string_character_model();
    let units = ops.as_character_text(s).index_units(model);
    let index = index::resolve_with(&ops.as_str(idx), units.len(), numbers)?;
    let result = if start {
        word_start(&units, index)
    } else {
        word_end(&units, index)
    };
    Ok(ops.new_int(i64::try_from(result).unwrap_or(i64::MAX)))
}

/// The start of the word containing (clamped) `index` — walk left over word
/// chars. A non-word char at `index` is its own word start.
fn word_start(units: &[u32], index: i64) -> usize {
    let n = units.len();
    if n == 0 {
        return 0;
    }
    let last = i64::try_from(n - 1).unwrap_or(i64::MAX);
    let i = index.min(last);
    if i <= 0 {
        return 0;
    }
    let i = usize::try_from(i).unwrap_or(0);
    if !is_word_unit(units[i]) {
        return i;
    }
    let mut j = i;
    while j > 0 && is_word_unit(units[j - 1]) {
        j -= 1;
    }
    j
}

/// The end (one past the last char) of the word containing (clamped) `index` —
/// walk right over word chars. A non-word char advances exactly one.
fn word_end(units: &[u32], index: i64) -> usize {
    let n = units.len();
    if index >= i64::try_from(n).unwrap_or(i64::MAX) {
        return n;
    }
    let i = usize::try_from(index.max(0)).unwrap_or(0);
    let mut cur = i;
    while cur < n && is_word_unit(units[cur]) {
        cur += 1;
    }
    if cur == i { cur + 1 } else { cur }
}

/// `Tcl_UniCharIsWordChar`: a letter, a decimal digit or connector
/// punctuation.
fn is_word_unit(unit: u32) -> bool {
    runtime_characters().is(CharacterClass::Word, unit)
}

/// [`dispatch_canon`] as `release`'s `string` runs `sub`: its numerals, and
/// the usage `first` and `last` give, whose words 8.4 names `subString
/// string` and whose last index 9.0 names `lastIndex`.
pub fn dispatch_canon_in<O: ValueOps>(
    ops: &mut O,
    sub: &str,
    rest: &[O::Value],
    release: TclVersion,
) -> Option<Result<O::Value, CmdError>> {
    if sub == "replace" {
        return Some(replace_in(ops, rest, release, false));
    }
    if let ("repeat", [s, count]) = (sub, rest) {
        return Some(repeat_in(ops, s, count, release));
    }
    if let ("index", [s, idx]) = (sub, rest) {
        return Some(index_with_model(
            ops,
            s,
            idx,
            release.number_syntax(),
            release.string_character_model(),
        ));
    }
    if matches!(sub, "first" | "last") {
        let [needle, hay, ..] = rest else {
            return Some(Err(search_usage(sub, release)));
        };
        if rest.len() > 3 {
            return Some(Err(search_usage(sub, release)));
        }
        return Some(search_value(
            ops,
            needle,
            hay,
            rest.get(2),
            sub == "last",
            |spec, len| {
                index::read_under(spec, len, release)
                    .on_this_host()
                    .ok_or_else(|| index::bad_index_under(spec, release))
            },
        ));
    }
    dispatch_canon(ops, sub, rest, release.number_syntax())
}

fn search_usage(sub: &str, release: TclVersion) -> CmdError {
    let usage = match release {
        TclVersion::V8_4 => format!("string {sub} subString string ?startIndex?"),
        TclVersion::V9_0 | TclVersion::V9_1 if sub == "last" => {
            "string last needleString haystackString ?lastIndex?".to_owned()
        }
        _ => format!("string {sub} needleString haystackString ?startIndex?"),
    };
    CmdError::wrong_args(&usage)
}

/// Dispatch a `string` subcommand from the raw argument vector (`args[0]` is the
/// subcommand). Convenience over [`dispatch_canon`] for a runtime that does not
/// pre-resolve abbreviations; exact subcommand names only.
pub fn dispatch<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    numbers: NumberSyntax,
) -> Option<Result<O::Value, CmdError>> {
    let sub = ops.as_str(args.first()?).to_string();
    dispatch_canon(ops, &sub, &args[1..], numbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// tclsh 8.5.19 and 8.6.18 under a 2 GiB address-space limit: `string
    /// repeat a 2147483647` is `out of memory allocating
    /// 18446744071562067968 bytes` and `string repeat ab 1073741823` `…
    /// 2147483647 bytes`; 8.4.20 panics `unable to alloc 2147483648 bytes`.
    #[test]
    fn a_refused_allocation_before_9_reads_as_its_release() {
        let refusal = |total, release| unallocated_before_9(total, release).into_parts();
        assert_eq!(
            refusal(i32::MAX, TclVersion::V8_6),
            (
                "string size overflow, out of memory allocating 18446744071562067968 bytes"
                    .to_owned(),
                Some("TCL MEMORY".to_owned())
            )
        );
        assert_eq!(
            refusal(i32::MAX - 1, TclVersion::V8_5).0,
            "string size overflow, out of memory allocating 2147483647 bytes"
        );
        assert_eq!(
            refusal(i32::MAX, TclVersion::V8_4),
            ("unable to alloc 2147483648 bytes".to_owned(), None)
        );
    }

    fn units(s: &str) -> Vec<u32> {
        s.chars().map(u32::from).collect()
    }

    /// A throwaway string-only `ValueOps` for the `first`/`last` index tests.
    #[derive(Default)]
    struct StrOps;

    impl ValueOps for StrOps {
        type Value = String;
        fn new_str(&mut self, s: &str) -> String {
            s.to_owned()
        }
        fn new_int(&mut self, n: i64) -> String {
            n.to_string()
        }
        fn new_double(&mut self, f: f64) -> String {
            tcl_syntax::number::format_double(f)
        }
        fn new_bool(&mut self, b: bool) -> String {
            (if b { "1" } else { "0" }).to_owned()
        }
        fn new_list(&mut self, items: Vec<String>) -> String {
            items.join(" ")
        }
        fn as_str(&mut self, v: &String) -> std::rc::Rc<str> {
            std::rc::Rc::from(v.as_str())
        }
        fn as_int(&mut self, v: &String) -> Result<i64, tcl_syntax::value::ValueError> {
            v.parse()
                .map_err(|_| tcl_syntax::value::ValueError::NotInteger(v.clone()))
        }
        fn as_double(&mut self, _v: &String) -> Result<f64, tcl_syntax::value::ValueError> {
            Ok(0.0)
        }
        fn as_bool(&mut self, _v: &String) -> Result<bool, tcl_syntax::value::ValueError> {
            Ok(false)
        }
        fn list_elements(
            &mut self,
            v: &String,
        ) -> Result<Vec<String>, tcl_syntax::value::ValueError> {
            Ok(v.split_whitespace().map(str::to_owned).collect())
        }
    }

    fn last_of(needle: &str, haystack: &str, last_index: Option<&str>) -> i64 {
        let mut ops = StrOps;
        let n = needle.to_owned();
        let h = haystack.to_owned();
        let li = last_index.map(str::to_owned);
        let r = last(&mut ops, &n, &h, li.as_ref(), NumberSyntax::Tcl90).expect("string last");
        r.parse().unwrap()
    }

    /// `string <words>` through [`dispatch`] under `numbers`, with the
    /// thread's installed grammar set to `ambient` so an answer that read it
    /// instead would show.
    fn string_under(words: &[&str], numbers: NumberSyntax, ambient: NumberSyntax) -> String {
        use tcl_syntax::number::{runtime_syntax, set_runtime_syntax};
        let restore = runtime_syntax();
        set_runtime_syntax(ambient);
        let args: Vec<String> = words.iter().map(|&w| w.to_owned()).collect();
        let answer = dispatch(&mut StrOps, &args, numbers).expect("a core subcommand");
        set_runtime_syntax(restore);
        answer.unwrap_or_else(|error| format!("error: {}", error.message()))
    }

    #[test]
    fn index_words_read_under_the_grammar_the_caller_names() {
        // Regression (#2126): the string cores read their index words under
        // the thread's installed grammar, so a caller under a stated profile
        // got whichever release the process last pinned. Measured with
        // LANG=C.UTF-8 on tclsh 8.4.20, 8.5.19 and 8.6.18 (the 8.x column,
        // identical on all three but 8.4's wording of `bad index`) and 9.0.4
        // and 9.1.0 (the 9.x column):
        //   string range abcdefghijkl 010 end           ijkl | kl
        //   string range abcdefghijkl 0 end-010         abcd | ab
        //   string range abcdefghijkl 1_0 end           bad index | kl
        //   string range abcdefghijkl 0d1 end           bad index | bcdefghijkl
        //   string index abcdefghijkl 010               i | k
        //   string index abcdefghijkl end-010           d | b
        //   string wordstart {abcdefgh ijkl mnop} 010   8 | 9
        //   string wordend {abcdefgh ijkl mnop} 010     9 | 13
        //   string wordstart {abcdefgh ijkl mnop} end-010   9 | 0
        //   string first a aaaaaaaaaaaaaa 010           8 | 10
        //   string last a aaaaaaaaaaaaaa 010            8 | 10
        //   string replace abcdefghijkl 010 010 Z       abcdefghZjkl | abcdefghijZl
        //   string toupper abcdefghijkl 010 010         abcdefghIjkl | abcdefghijKl
        let bad = |spec: &str| {
            format!("error: bad index \"{spec}\": must be integer?[+-]integer? or end?[+-]integer?")
        };
        let rows: &[(&[&str], String, String)] = &[
            (
                &["range", "abcdefghijkl", "010", "end"],
                "ijkl".into(),
                "kl".into(),
            ),
            (
                &["range", "abcdefghijkl", "0", "end-010"],
                "abcd".into(),
                "ab".into(),
            ),
            (
                &["range", "abcdefghijkl", "1_0", "end"],
                bad("1_0"),
                "kl".into(),
            ),
            (
                &["range", "abcdefghijkl", "0d1", "end"],
                bad("0d1"),
                "bcdefghijkl".into(),
            ),
            (&["index", "abcdefghijkl", "010"], "i".into(), "k".into()),
            (
                &["index", "abcdefghijkl", "end-010"],
                "d".into(),
                "b".into(),
            ),
            (
                &["wordstart", "abcdefgh ijkl mnop", "010"],
                "8".into(),
                "9".into(),
            ),
            (
                &["wordend", "abcdefgh ijkl mnop", "010"],
                "9".into(),
                "13".into(),
            ),
            (
                &["wordstart", "abcdefgh ijkl mnop", "end-010"],
                "9".into(),
                "0".into(),
            ),
            (
                &["first", "a", "aaaaaaaaaaaaaa", "010"],
                "8".into(),
                "10".into(),
            ),
            (
                &["last", "a", "aaaaaaaaaaaaaa", "010"],
                "8".into(),
                "10".into(),
            ),
            (
                &["replace", "abcdefghijkl", "010", "010", "Z"],
                "abcdefghZjkl".into(),
                "abcdefghijZl".into(),
            ),
            (
                &["toupper", "abcdefghijkl", "010", "010"],
                "abcdefghIjkl".into(),
                "abcdefghijKl".into(),
            ),
        ];
        // 8.4 words its `bad index` for its own grammar.
        let tcl84 = |tcl8: &str| {
            tcl8.replace(
                "must be integer?[+-]integer? or end?[+-]integer?",
                "must be integer or end?-integer?",
            )
        };
        for (words, tcl8, tcl9) in rows {
            assert_eq!(
                string_under(words, NumberSyntax::Tcl84, NumberSyntax::Tcl90),
                tcl84(tcl8),
                "{words:?} under Tcl84"
            );
            assert_eq!(
                &string_under(words, NumberSyntax::Tcl85, NumberSyntax::Tcl90),
                tcl8,
                "{words:?} under Tcl85"
            );
            assert_eq!(
                &string_under(words, NumberSyntax::Tcl90, NumberSyntax::Tcl85),
                tcl9,
                "{words:?} under Tcl90"
            );
        }
        // `string insert` is 9.0's (8.6.18: `unknown or ambiguous subcommand`);
        // 9.0.4 and 9.1.0 read `010` as 10.
        assert_eq!(
            string_under(
                &["insert", "abcdefghijkl", "010", "Z"],
                NumberSyntax::Tcl90,
                NumberSyntax::Tcl85
            ),
            "abcdefghijZkl"
        );
    }

    #[test]
    fn string_last_empty_haystack_with_index_does_not_panic() {
        // `string last a "" 0` must return -1, not panic on an
        // out-of-bounds slice of the empty haystack.
        assert_eq!(last_of("a", "", Some("0")), -1);
        assert_eq!(last_of("a", "", None), -1);
        // Needle longer than haystack with an explicit index.
        assert_eq!(last_of("abc", "ab", Some("1")), -1);
    }

    #[test]
    fn string_last_basic() {
        assert_eq!(last_of("a", "banana", None), 5);
        assert_eq!(last_of("an", "banana", None), 3);
        assert_eq!(last_of("an", "banana", Some("2")), 1);
        assert_eq!(last_of("z", "banana", None), -1);
    }

    #[test]
    fn string_compare_equal_share_option_and_unicode_semantics() {
        let mut ops = StrOps;
        assert_eq!(
            compare(
                &mut ops,
                &[
                    "-noc".to_owned(),
                    "-len".to_owned(),
                    "2".to_owned(),
                    "ABxx".to_owned(),
                    "abYY".to_owned(),
                ],
                CompareMode::Compare,
            )
            .unwrap(),
            "0"
        );
        // Tcl folds before applying -length: U+0130 lowercases to `i` plus a
        // combining dot, whose first character compares equal to `i`.
        assert_eq!(
            compare(
                &mut ops,
                &[
                    "-nocase".to_owned(),
                    "-length".to_owned(),
                    "1".to_owned(),
                    "\u{0130}".to_owned(),
                    "i".to_owned(),
                ],
                CompareMode::Equal,
            )
            .unwrap(),
            "1"
        );
        assert_eq!(
            compare(
                &mut ops,
                &["-bogus".to_owned(), "a".to_owned(), "b".to_owned()],
                CompareMode::Equal,
            )
            .unwrap_err()
            .message(),
            "bad option \"-bogus\": must be -nocase or -length"
        );
    }

    #[test]
    fn word_start_finds_word_boundaries() {
        // Tcl `string wordstart` semantics. "abc def" = indices a0 b1 c2 ' '3 d4 e5 f6.
        let c = units("abc def");
        assert_eq!(word_start(&c, 1), 0); // inside "abc"
        assert_eq!(word_start(&c, 5), 4); // inside "def"
        assert_eq!(word_start(&c, 3), 3); // the space is its own word
        assert_eq!(word_start(&c, 0), 0);
        assert_eq!(word_start(&c, 100), 4); // clamps to last char of "def"
        assert_eq!(word_start(&[], 3), 0); // empty
    }

    #[test]
    fn totitle_first_char_uses_titlecase_not_uppercase() {
        let mut ops = StrOps;
        let title = |ops: &mut StrOps, s: &str| {
            case_convert(
                ops,
                &[s.to_owned()],
                CaseMode::Title,
                "u",
                NumberSyntax::Tcl90,
            )
            .unwrap()
        };
        // The Latin dz digraph (U+01F3) titlecases to Dž (U+01F2), not the
        // uppercase DZ (U+01F1) — string-17.7; the rest is lowercased.
        assert_eq!(title(&mut ops, "\u{01F3}BCabc"), "\u{01F2}bcabc");
        assert_eq!(title(&mut ops, "\u{01C9}x"), "\u{01C8}x"); // lj → Lj
        // A non-digraph first char still titlecases to its uppercase.
        assert_eq!(title(&mut ops, "hELLO"), "Hello");
        // `toupper` of the digraph is the uppercase form (U+01F1), not titlecase.
        assert_eq!(
            case_convert(
                &mut ops,
                &["\u{01F3}".to_owned()],
                CaseMode::Upper,
                "u",
                NumberSyntax::Tcl90
            )
            .unwrap(),
            "\u{01F1}"
        );
    }

    #[test]
    fn case_mapping_is_simple_not_full() {
        // C's `Tcl_UtfTo{Upper,Lower,Title}` map one code point to one code
        // point through `Tcl_UniCharTo{Upper,Lower,Title}` (`tclUtf.c:1777-1858`),
        // which hold only Unicode's *simple* mappings — so a Rust *full* mapping
        // that expands has no C counterpart and the character is preserved.
        assert_eq!(simple_upper('\u{00DF}'), '\u{00DF}'); // ß, not SS
        assert_eq!(simple_upper('\u{FB01}'), '\u{FB01}'); // ﬁ, not FI
        // …but an expanding *full* mapping does not imply the character has no
        // simple mapping, and U+0130 is the one place that matters: its full
        // lowercase is `i` + U+0307, while `Tcl_UniCharToLower` maps it to plain
        // `i` (`UnicodeData.txt` field 13 = 0069). Inferring identity from the
        // expansion alone made `string tolower` and `STR_LOWER` disagree with C.
        // It is the only such code point — the only one in Unicode whose full
        // lowercase expands at all.
        assert_eq!(simple_lower('\u{0130}'), 'i');
        // Ordinary 1:1 mappings still apply, including the shrinking ones.
        assert_eq!(simple_upper('a'), 'A');
        assert_eq!(simple_lower('É'), 'é');
        assert_eq!(simple_upper('\u{0131}'), 'I'); // ı (2 bytes) → I (1 byte)
        // C's length guard keeps a mapping that would *grow* the UTF-8 encoding
        // ("only copy the upper case char to dst if its size is <= the original
        // char", `tclUtf.c:1338-1345`): ɐ (U+0250, 2 bytes) does not become
        // Ɐ (U+2C6F, 3 bytes).
        assert_eq!(simple_upper('\u{0250}'), '\u{0250}');
        // Titlecase differs from uppercase only for the Latin digraphs.
        assert_eq!(simple_title('\u{01F3}'), '\u{01F2}'); // dz → Dž
        assert_eq!(simple_title('h'), 'H');
        // `Tcl_UtfToTitle`'s rest-of-string rule lowercases, except the Georgian
        // Mtavruli block it deliberately skips (`tclUtf.c:1452-1456`).
        assert_eq!(simple_title_rest('A'), 'a');
        assert_eq!(simple_title_rest('\u{1C90}'), '\u{1C90}');
        assert_eq!(simple_title_rest('\u{1CC0}'), '\u{1CC0}'); // just past the block
    }

    #[test]
    fn word_end_finds_word_boundaries() {
        // Tcl `string wordend` — end is one past the last word char.
        let c = units("abc def");
        assert_eq!(word_end(&c, 1), 3); // end of "abc" (exclusive)
        assert_eq!(word_end(&c, 4), 7); // end of "def"
        assert_eq!(word_end(&c, 3), 4); // a non-word char advances exactly one
        assert_eq!(word_end(&c, 100), 7); // past end → length
    }

    #[test]
    fn string_last_empty_haystack_is_minus_one_not_panic() {
        // Regression: `string last a {} 0` clamped `last` to 0 and then sliced
        // an empty haystack, panicking. An empty haystack holds no match → -1.
        assert_eq!(last_of("a", "", Some("0")), -1);
        assert_eq!(last_of("a", "", None), -1);
        assert_eq!(last_of("abc", "", Some("end")), -1);
    }

    #[test]
    fn string_last_finds_last_occurrence() {
        assert_eq!(last_of("a", "banana", None), 5);
        assert_eq!(last_of("an", "banana", None), 3);
        // Bounded search: last "an" ending at or before index 2.
        assert_eq!(last_of("an", "banana", Some("2")), 1);
        // No match → -1.
        assert_eq!(last_of("z", "banana", None), -1);
    }

    fn repeat_of(s: &str, count: &str) -> Result<String, CmdError> {
        let mut ops = StrOps;
        repeat(&mut ops, &s.to_owned(), &count.to_owned())
    }

    #[test]
    fn string_repeat_bounds_the_result_before_allocating() {
        // Regression (#2127): `repeat` used to hand `count` straight to
        // `str::repeat`, which aborts where the allocator refuses. The count
        // asks for more than any address space holds, because a host may grant
        // a smaller one and the test would fill it (#3848). C refuses first —
        // tclsh 9.0.5/9.1.0:
        //   % string repeat ab 100000000000000000
        //   string size overflow: unable to alloc 200000000000000000 bytes
        let err = repeat_of("ab", "100000000000000000").expect_err("bounded");
        assert_eq!(
            err.message(),
            "string size overflow: unable to alloc 200000000000000000 bytes"
        );
        // The byte count is the *byte* length of the string rep, not the
        // character count: tclsh 9.0.4 reports `string repeat \u00e9
        // 100000000000000000` as 200000000000000000 bytes too.
        let err = repeat_of("\u{e9}", "100000000000000000").expect_err("bounded");
        assert_eq!(
            err.message(),
            "string size overflow: unable to alloc 200000000000000000 bytes"
        );
        // `count * length` is computed in `Tcl_Size` and wraps, and C reports
        // the wrapped value verbatim — tclsh 9.0.4:
        //   % string repeat ab 5000000000000000000
        //   string size overflow: unable to alloc -8446744073709551616 bytes
        let err = repeat_of("ab", "5000000000000000000").expect_err("bounded");
        assert_eq!(
            err.message(),
            "string size overflow: unable to alloc -8446744073709551616 bytes"
        );
        // `count > TCL_SIZE_MAX - 1` is a different message — tclsh 9.0.4:
        //   % string repeat ab 9223372036854775807
        //   max size for a Tcl value (9223372036854775807 bytes) exceeded
        let err = repeat_of("ab", "9223372036854775807").expect_err("bounded");
        assert_eq!(
            err.message(),
            "max size for a Tcl value (9223372036854775807 bytes) exceeded"
        );
        // …but an empty string short-circuits before either check, so even that
        // count is the empty string and not an error (tclsh 9.0.4:
        // `string repeat {} 9223372036854775807` → {}).
        assert_eq!(repeat_of("", "9223372036854775807").unwrap(), "");
        // Ordinary repeats are untouched.
        assert_eq!(repeat_of("ab", "3").unwrap(), "ababab");
        assert_eq!(repeat_of("ab", "0").unwrap(), "");
        assert_eq!(repeat_of("ab", "-1").unwrap(), "");
    }
}
