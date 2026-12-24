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
//! `Result<O::Value, CmdError>`. Physical indexed consumers select original C
//! storage/units or Jim UTF traversal through [`NativeIndexOps`]. Neutral
//! adapters use their independently authored lexical character model.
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

mod native_c;
pub use native_c::NativeCStringStorage;
mod native_compiled;
pub use native_compiled::{
    compiled_find, compiled_index, compiled_qualifiers, compiled_range, compiled_tail,
    registered_index_instruction,
};
mod native_range;
pub use native_range::{NativeCompiledRangeResult, compiled_immediate_range};
mod native_trim;
pub use native_trim::compiled_trim;
pub(crate) mod units;
pub use units::lossy_text;

use crate::index::NativeIndexOps;
use tcl_dialect::TclVersion;
use tcl_syntax::number::NumberSyntax;
use tcl_syntax::raw_string::RawString;
use tcl_syntax::value::ValueOps;

use crate::error::CmdError;
use crate::index;
use crate::value_size;

/// `string length str` — the character count.
pub fn length<O: ValueOps>(ops: &mut O, s: &O::Value) -> Result<O::Value, CmdError> {
    let n = ops.native_char_len(s)?;
    Ok(ops.new_int(i64::try_from(n).unwrap_or(i64::MAX)))
}

/// `string bytelength str` counts the original Tcl string representation.
pub fn bytelength<O: ValueOps>(ops: &mut O, s: &O::Value) -> Result<O::Value, CmdError> {
    let length = match ops.native_string_bytes(s) {
        // C 8.6 writes each half of a surrogate pair in three bytes.
        Ok(bytes) if units::release(ops) == TclVersion::V8_6 => {
            bytes.len() + 2 * bytes.iter().filter(|&&byte| byte >= 0xf0).count()
        }
        Ok(bytes) => bytes.len(),
        Err(tcl_syntax::value::ValueError::CommandProtocolUnavailable(_)) => {
            modified_utf8_length(&ops.checked_character_view(s)?)
        }
        Err(error) => return Err(error.into()),
    };
    Ok(ops.new_int(i64::try_from(length).unwrap_or(i64::MAX)))
}

/// The bytes of `text` in Tcl's internal form, modified UTF-8, which spells a
/// NUL in two and keeps every character within three (`TCL_UTF_MAX` 3 in
/// 8.4 to 8.6) — `string bytelength` where no native string bytes exist.
fn modified_utf8_length(text: &str) -> usize {
    text.chars()
        .map(|c| match u32::from(c) {
            1..0x80 => 1,
            0 | 0x80..0x800 => 2,
            _ => 3,
        })
        .sum()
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
    crate::ensemble::resolve_subcommand(subs, word, true).ok_or_else(|| {
        let message =
            crate::ensemble::unknown_subcommand_message(subs, word, true, b"::tcl::string");
        let word = String::from_utf8_lossy(word);
        CmdError::with_error_code(
            String::from_utf8_lossy(&message).into_owned(),
            tcl_syntax::list::join_list(["TCL", "LOOKUP", "SUBCOMMAND", word.as_ref()]),
        )
    })
}

/// `string index str charIndex` — the one-character string at `idx`, or empty
/// when out of range.
pub fn index<O: NativeIndexOps>(
    ops: &mut O,
    s: &O::Value,
    idx: &O::Value,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    index::run_created_index_result(ops, |ops| {
        if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
            let prepared = index::prepare_jim_indices(ops, &[idx])?;
            let raw = RawString::from_bytes(ops.index_operand_bytes(s)?);
            let len = ops.index_character_count(s)?;
            let i = match prepared {
                Some(indices) => index::resolve_jim_encoding(indices[0], len),
                None => index::resolve_value_with(ops, idx, len, numbers)?,
            };
            return Ok(match usize::try_from(i) {
                Ok(i) => ops.new_bytes(&raw.jim084_character_bytes(i, len)?),
                Err(_) => ops.empty(),
            });
        }
        if let Some(version) = ops.index_c_version() {
            return native_c::original_index(ops, s, idx, version);
        }
        let release = units::release(ops);
        let chars = units::characters(ops, s, release)?;
        let i = index::resolve_value_with(ops, idx, chars.len(), numbers)?;
        match usize::try_from(i).ok().and_then(|i| chars.get(i)) {
            Some(&unit) => Ok(units::value(ops, &[unit], release)),
            None => Ok(ops.empty()),
        }
    })
}

/// The completed Jim range recipe, borrowed before result-role transfer.
pub struct NativeJimStringRangeConstruction<'a, V> {
    original: &'a V,
    first: &'a V,
    last: &'a V,
    result: &'a index::IndexResult<V>,
}

impl<V> NativeJimStringRangeConstruction<'_, V> {
    /// The actual selected source and index operands.
    #[must_use]
    pub fn operands(&self) -> [&V; 3] {
        [self.original, self.first, self.last]
    }

    /// The actual selected borrowed or created output.
    #[must_use]
    pub fn result(&self) -> &V {
        match self.result {
            index::IndexResult::Borrowed(value)
            | index::IndexResult::Created(value)
            | index::IndexResult::Detached(value)
            | index::IndexResult::ReturnedOwnedTransport(value) => value,
        }
    }
}

/// `string range str first last` — the inclusive character slice, clamped.
pub fn range<O: NativeIndexOps>(
    ops: &mut O,
    s: &O::Value,
    first: &O::Value,
    last: &O::Value,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    index::run_index_result_using(ops, |ops, operation| {
        if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
            let raw = RawString::from_bytes(ops.index_operand_bytes(s)?);
            let len = ops.index_character_count(s)?;
            let low = index::resolve_value_with(ops, first, len, numbers)?.max(0);
            let high = index::resolve_value_with(ops, last, len, numbers)?;
            let result = match (usize::try_from(low), usize::try_from(high)) {
                (Ok(0), Ok(last)) if last.saturating_add(1) >= len => {
                    index::IndexResult::Borrowed(s.clone())
                }
                (Ok(first), Ok(last)) => {
                    let (bytes, count) = raw.jim084_range_bytes(first, last, len)?;
                    index::IndexResult::Created(if len == raw.bytes().len() {
                        ops.new_bytes(&bytes)
                    } else {
                        ops.new_jim_string(&bytes, count)
                    })
                }
                _ => index::IndexResult::Created(ops.empty()),
            };
            let recorded = ops.check_index_operation(operation).and_then(|()| {
                ops.completed_jim_string_range(
                    operation,
                    &NativeJimStringRangeConstruction {
                        original: s,
                        first,
                        last,
                        result: &result,
                    },
                )
            });
            if let Err(first) = recorded {
                ops.retain_index_failure(&first);
                match result {
                    index::IndexResult::Created(created)
                    | index::IndexResult::Detached(created)
                    | index::IndexResult::ReturnedOwnedTransport(created) => {
                        ops.discard_owned_index_result(created);
                    }
                    index::IndexResult::Borrowed(borrowed) => drop(borrowed),
                }
                return Err(first);
            }
            return Ok(result);
        }
        if let Some(version) = ops.index_c_version() {
            return native_c::original_range(ops, s, first, last, version)
                .map(index::IndexResult::Created);
        }
        let release = units::release(ops);
        let chars = units::characters(ops, s, release)?;
        let len = chars.len();
        let lo = index::resolve_value_with(ops, first, len, numbers)?.max(0);
        let hi = index::resolve_value_with(ops, last, len, numbers)?;
        let Ok(lo) = usize::try_from(lo) else {
            return Ok(index::IndexResult::Created(ops.empty()));
        };
        if hi < 0 || lo >= len || lo > usize::try_from(hi).unwrap_or(usize::MAX) {
            return Ok(index::IndexResult::Created(ops.empty()));
        }
        let hi = usize::try_from(hi).unwrap_or(usize::MAX).min(len - 1);
        Ok(index::IndexResult::Created(units::value(
            ops,
            &chars[lo..=hi],
            release,
        )))
    })
}

/// `string reverse str`.
pub fn reverse<O: ValueOps>(ops: &mut O, s: &O::Value) -> Result<O::Value, CmdError> {
    if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
        let raw = RawString::from_bytes(ops.as_bytes(s)).jim084_reversed();
        return Ok(ops.new_bytes(&raw.bytes()));
    }
    let release = units::release(ops);
    let chars = units::characters(ops, s, release)?;
    Ok(units::value(
        ops,
        &units::reversed(&chars, release),
        release,
    ))
}

/// `string repeat str count` — `count` (clamped at 0) copies, with the result
/// size put to the allocator before anything is written.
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
/// `length` is the **byte** length of the string rep, matching C's non-unichar
/// branch: tclsh 9.0.4 reports `string repeat \u00e9 100000000000` as
/// `200000000000 bytes`, two per character, not one.
pub fn repeat<O: ValueOps>(
    ops: &mut O,
    s: &O::Value,
    count: &O::Value,
) -> Result<O::Value, CmdError> {
    let count = prepare_repeat_count(ops, count)?;
    repeat_with_count(ops, s, count)
}

/// Convert a repeat count using the selected native operand grammar.
///
/// Hosts with allocation limits can retain this result, charge the actual
/// source byte length times its nonnegative count, then call
/// [`repeat_with_count`] without evaluating or coercing the operand again.
pub fn prepare_repeat_count<O: ValueOps>(ops: &mut O, count: &O::Value) -> Result<i64, CmdError> {
    // Jim_GetWideExpr is shared with increment's amount conversion. Its safe
    // expression phase cannot dispatch public commands or read variables.
    let n = if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
        use tcl_syntax::value::{IntegerOperandError, IntegerOperandGrammar};
        let value = match IntegerOperandGrammar::SafeIntegerExpression.prepare(ops, count) {
            Ok(value) => value,
            Err(IntegerOperandError::Integer(error)) => return Err(error.into()),
            Err(error @ IntegerOperandError::SafeExpression) => {
                return Err(CmdError::new_bytes(
                    error
                        .safe_expression_message_bytes(&ops.as_bytes(count))
                        .expect("safe expression failure has its authored byte message"),
                ));
            }
        };
        ops.pin_value(&value);
        let integer = ops.as_int(&value);
        ops.unpin_value(&value);
        integer?
    } else if units::release(ops) < TclVersion::V9_0 {
        i64::from(ops.as_c_int(count)?)
    } else {
        ops.as_int(count)?
    };
    Ok(n)
}

/// Build a repeated string from a count already converted by
/// [`prepare_repeat_count`]. Source bytes are copied without Unicode projection.
pub fn repeat_with_count<O: ValueOps>(
    ops: &mut O,
    s: &O::Value,
    n: i64,
) -> Result<O::Value, CmdError> {
    if n <= 0 {
        return Ok(ops.empty());
    }
    if n == 1 {
        return Ok(s.clone());
    }
    let src = ops.as_bytes(s);
    let len = i64::try_from(src.len()).unwrap_or(i64::MAX);
    if len == 0 {
        return Ok(ops.empty());
    }
    if n > i64::MAX - 1 {
        return Err(CmdError::new(format!(
            "max size for a Tcl value ({} bytes) exceeded",
            i64::MAX
        )));
    }
    let total = n.wrapping_mul(len);
    let overflow = || {
        CmdError::with_error_code(
            format!("string size overflow: unable to alloc {total} bytes"),
            "TCL MEMORY",
        )
    };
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
    let mut out = Vec::new();
    out.try_reserve_exact(capacity).map_err(|_| overflow())?;
    let n = usize::try_from(n).unwrap_or(0);
    for _ in 0..n {
        out.extend_from_slice(&src);
    }
    Ok(ops.new_bytes(&out))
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
    if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
        return jim_compare(ops, args, mode, &usage);
    }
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
        let option = ops.try_as_str(&args[i])?;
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

    let release = units::release(ops);
    let key = |ops: &mut O, value: &O::Value| -> Result<Vec<u32>, CmdError> {
        let mut chars = units::decode(&ops.native_string_bytes(value)?, release);
        if nocase {
            chars = units::lower(&chars);
        }
        if let Some(n) = length {
            chars.truncate(n);
        }
        Ok(chars)
    };
    let ordering = key(ops, &args[i])?.cmp(&key(ops, &args[i + 1])?);
    Ok(match mode {
        CompareMode::Equal => ops.new_bool(ordering.is_eq()),
        CompareMode::Compare => ops.new_int(match ordering {
            core::cmp::Ordering::Less => -1,
            core::cmp::Ordering::Equal => 0,
            core::cmp::Ordering::Greater => 1,
        }),
    })
}

fn jim_compare<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    mode: CompareMode,
    usage: &str,
) -> Result<O::Value, CmdError> {
    if args.len() < 2 {
        return Err(CmdError::wrong_args(usage));
    }
    let option_end = args.len() - 2;
    let mut i = 0;
    let mut nocase = false;
    let mut length = None;
    while i < option_end {
        let option = ops.as_bytes(&args[i]);
        if option.len() > 1 && b"-nocase".starts_with(&option) {
            nocase = true;
            i += 1;
        } else if option.len() > 1 && b"-length".starts_with(&option) && i + 1 < option_end {
            length = usize::try_from(ops.as_int(&args[i + 1])?).ok();
            i += 2;
        } else {
            return Err(CmdError::wrong_args(usage));
        }
    }
    if matches!(mode, CompareMode::Equal) && !nocase && length.is_none() {
        let left = ops.native_string_bytes(&args[i])?;
        let right = ops.native_string_bytes(&args[i + 1])?;
        return Ok(ops.new_bool(left == right));
    }
    let ordering = jim_object_compare(ops, &args[i], &args[i + 1], length, nocase)?;
    Ok(match mode {
        CompareMode::Equal => ops.new_bool(ordering.is_eq()),
        CompareMode::Compare => ops.new_int(match ordering {
            core::cmp::Ordering::Less => -1,
            core::cmp::Ordering::Equal => 0,
            core::cmp::Ordering::Greater => 1,
        }),
    })
}

/// Jim's object comparison reads native string units and the retained count of
/// each original object. The same comparison selects dictionary self keys.
pub fn jim_object_compare<O: ValueOps>(
    ops: &mut O,
    left: &O::Value,
    right: &O::Value,
    length: Option<usize>,
    nocase: bool,
) -> Result<core::cmp::Ordering, CmdError> {
    let left_bytes = ops.native_string_bytes(left)?;
    let mut left_count = ops.native_char_len(left)?;
    let right_bytes = ops.native_string_bytes(right)?;
    let mut right_count = ops.native_char_len(right)?;
    if let Some(limit) = length {
        left_count = left_count.min(limit);
        right_count = right_count.min(limit);
    }
    Ok(RawString::from_bytes(left_bytes).jim084_compare(
        left_count,
        &RawString::from_bytes(right_bytes),
        right_count,
        nocase,
    )?)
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
pub fn case_convert<O: NativeIndexOps>(
    ops: &mut O,
    args: &[O::Value],
    mode: CaseMode,
    usage: &str,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    index::run_created_index_result(ops, |ops| {
        if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
            use tcl_syntax::raw_string::JimCaseMapping;
            let (mapping, usage) = match mode {
                CaseMode::Upper => (JimCaseMapping::Upper, "string toupper string"),
                CaseMode::Lower => (JimCaseMapping::Lower, "string tolower string"),
                CaseMode::Title => (JimCaseMapping::Title, "string totitle string"),
            };
            let [value] = args else {
                return Err(CmdError::wrong_args(usage));
            };
            let mapped =
                RawString::from_bytes(ops.index_operand_bytes(value)?).jim084_case_mapped(mapping);
            return Ok(ops.new_bytes(&mapped.bytes()));
        }
        let (s, first_spec, last_spec) = match args {
            [s] => (s, None, None),
            [s, f] => (s, Some(f), None),
            [s, f, l] => (s, Some(f), Some(l)),
            _ => return Err(CmdError::wrong_args(usage)),
        };
        let release = units::release(ops);
        let source = ops.index_operand_bytes(s)?;
        let chars = units::decode(&source, release);
        let len = chars.len();
        if len == 0 {
            return Ok(ops.empty());
        }
        let first = match first_spec {
            None => 0,
            Some(f) => index::resolve_value_with(ops, f, len, numbers)?.max(0),
        };
        let last = match last_spec {
            Some(l) => index::resolve_value_with(ops, l, len, numbers)?,
            None if first_spec.is_some() => first,
            None => i64::try_from(len).unwrap_or(i64::MAX) - 1,
        };
        // Per-character *simple* mapping throughout ([`simple_upper`] &co), the
        // way C's `Tcl_UtfTo{Upper,Lower,Title}` do it: `string toupper ß` is
        // `ß`, not `SS`. `string totitle`'s first character uses the Unicode
        // *titlecase* mapping (`Tcl_UniCharToTitle`), which differs from
        // uppercase only for the Latin DŽ/LJ/NJ/DZ digraphs (string-17.7), and
        // its remaining characters go through `Tcl_UtfToTitle`'s
        // lowercase-with-Georgian-exception rule.
        let convert = |idx: usize, c: char| {
            let i = i64::try_from(idx).unwrap_or(i64::MAX);
            if i < first || i > last {
                return c;
            }
            match mode {
                CaseMode::Upper => simple_upper(c),
                CaseMode::Lower => simple_lower(c),
                CaseMode::Title if i == first => simple_title(c),
                CaseMode::Title => simple_title_rest(c),
            }
        };
        let mapped = units::map_units(&chars, convert);
        if mapped == chars {
            return Ok(ops.new_bytes(&source));
        }
        Ok(units::value(ops, &mapped, release))
    })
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

/// The Unicode **simple** (1:1) case mapping of `c`, given its *full* mapping
/// iterator.
///
/// C's case conversions are strictly per-code-point — `Tcl_UtfToUpper` calls
/// `Tcl_UniCharToUpper` (`tclUtf.c:1777-1789`), a delta-encoded table with one
/// code point in and one out — whereas Rust's [`char::to_uppercase`] /
/// [`char::to_lowercase`] implement *full* mapping and can expand (`ß` → `SS`,
/// `İ` → `i` + U+0307).
///
/// An expanding mapping usually means the character has **no** simple mapping
/// (Unicode leaves `UnicodeData.txt`'s mapping field empty and puts the
/// multi-character form in `SpecialCasing.txt`), so it is left alone: `ß`,
/// `ﬁ`, `ŉ` and friends are identity under `Tcl_UniCharToUpper`. The one
/// exception is handled by [`simple_lower_exception`] — inferring identity from
/// expansion alone is wrong for it.
fn simple(c: char, mut full: impl Iterator<Item = char>) -> char {
    match (full.next(), full.next()) {
        (Some(m), None) => fit(c, m),
        _ => c,
    }
}

/// The lone character whose *full* lowercase mapping expands even though it has
/// a real 1:1 simple mapping: `İ` (U+0130) lowercases to `i` (U+0069) under
/// `Tcl_UniCharToLower`, while Rust's full mapping yields `i` + U+0307
/// (combining dot above).
///
/// U+0130 is the **only** such code point — it is the only one in Unicode whose
/// full lowercase expands at all (every other expanding lowercase in
/// `SpecialCasing.txt` is conditional on locale or final-sigma context, which C
/// does not implement either), so this exception is complete rather than a
/// sample. The expanding *uppercase* and *titlecase* mappings all do have empty
/// simple-mapping fields, so [`simple`]'s identity inference is correct there.
const fn simple_lower_exception(c: char) -> Option<char> {
    if c == '\u{0130}' { Some('i') } else { None }
}

/// `Tcl_UniCharToUpper` — the simple uppercase mapping of one character.
#[must_use]
pub fn simple_upper(c: char) -> char {
    simple(c, c.to_uppercase())
}

/// `Tcl_UtfToLower` — the simple lowercase mapping of one character, kept only
/// when it still [`fit`]s.
#[must_use]
pub fn simple_lower(c: char) -> char {
    fit(c, caseless(c))
}

/// `Tcl_UniCharToLower` — the simple lowercase mapping of one character, as
/// caseless comparisons take it: nothing is written back, so nothing need fit.
#[must_use]
pub fn caseless(c: char) -> char {
    if let Some(mapped) = simple_lower_exception(c) {
        return mapped;
    }
    let mut full = c.to_lowercase();
    match (full.next(), full.next()) {
        (Some(mapped), None) => mapped,
        _ => c,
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
/// [`caseless`], re-encoded.
///
/// This is the byte-shaped face of the crate's *one* case fold, for the
/// comparison cores that carry their keys as bytes ([`crate::sort`],
/// [`crate::lsearch`], [`crate::switch`]) rather than as `char`s. It is the
/// fold, not a second one: the per-character mapping is `caseless` and
/// nothing else, over the same [`utf8_char_at`] walk
/// [`crate::sort::dictionary_compare`] uses.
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
        out.extend_from_slice(caseless(c).encode_utf8(&mut buf).as_bytes());
        i += len;
    }
    out
}

/// `Tcl_UniCharToTitle` — the simple titlecase mapping of one character, which
/// equals the uppercase mapping except for the digraphs [`titlecase_digraph`]
/// knows about.
#[must_use]
pub fn simple_title(c: char) -> char {
    titlecase_digraph(c).map_or_else(|| simple_upper(c), |t| fit(c, t))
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

/// The Unicode titlecase mapping for the characters whose `Titlecase_Mapping`
/// differs from their `Uppercase_Mapping` — the Latin DŽ/LJ/NJ/DZ digraphs (all
/// three case forms of each map to the single title form). Every other character
/// titlecases to its uppercase mapping, so those return `None` (the caller falls
/// back to [`simple_upper`]).
fn titlecase_digraph(c: char) -> Option<char> {
    Some(match c {
        '\u{01C4}' | '\u{01C5}' | '\u{01C6}' => '\u{01C5}', // DŽ / Dž / dž → Dž
        '\u{01C7}' | '\u{01C8}' | '\u{01C9}' => '\u{01C8}', // LJ / Lj / lj → Lj
        '\u{01CA}' | '\u{01CB}' | '\u{01CC}' => '\u{01CB}', // NJ / Nj / nj → Nj
        '\u{01F1}' | '\u{01F2}' | '\u{01F3}' => '\u{01F2}', // DZ / Dz / dz → Dz
        _ => return None,
    })
}

/// Jim's counted `string replace` over its original UTF-8 representation.
fn replace_jim<O: NativeIndexOps>(
    ops: &mut O,
    args: &[O::Value],
) -> Result<index::IndexResult<O::Value>, CmdError> {
    // naming.string.original-counted-replacement-and-index-stages:
    // the original count precedes both original indices, including
    // when the subject itself is one of those Index headers.
    let len = ops.index_character_count(&args[0])?;
    let first = index::resolve_value(ops, &args[1], len)?.max(0);
    let last =
        index::resolve_value(ops, &args[2], len)?.min(i64::try_from(len).unwrap_or(i64::MAX) - 1);
    if last < first {
        return Ok(index::IndexResult::Borrowed(args[0].clone()));
    }
    let first = usize::try_from(first).map_err(|_| {
        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
            "original Jim replacement prefix extent",
        )
    })?;
    let last = usize::try_from(last).map_err(|_| {
        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
            "original Jim replacement after-part extent",
        )
    })?;
    let raw = RawString::from_bytes(ops.index_operand_bytes(&args[0])?);
    let (mut bytes, after) = raw.jim084_replacement_parts(first, last, len)?;
    let mut count = first;
    if let Some(replacement) = args.get(3) {
        let replacement = ops.index_operand_bytes(replacement)?;
        count += RawString::from_bytes(std::rc::Rc::clone(&replacement))
            .jim084_characters()
            .count();
        bytes.extend_from_slice(&replacement);
    }
    count += RawString::from_bytes(after.as_slice())
        .jim084_characters()
        .count();
    bytes.extend_from_slice(&after);
    Ok(index::IndexResult::Created(
        ops.new_jim_string(&bytes, count),
    ))
}

/// C's `string replace` through the selected release's original producer.
fn replace_c<O: NativeIndexOps>(
    ops: &mut O,
    args: &[O::Value],
    version: tcl_dialect::TclVersion,
) -> Result<index::IndexResult<O::Value>, CmdError> {
    // naming.string.original-counted-replacement-and-index-stages
    // docs/design/analysis/name-resolution-proofs/string-original-counted-replacement-and-index-stages.md
    // C84–86 reach original Unicode first. C9 reaches CharLength first
    // and defers Unicode until a range is actually replaced.
    let initial_units = if version < tcl_dialect::TclVersion::V9_0 {
        Some(ops.index_c_unicode_units(&args[0])?)
    } else {
        None
    };
    let len = match &initial_units {
        Some(units) => units.len(),
        None => ops.index_character_count(&args[0])?,
    };
    let end = i64::try_from(len).map_err(|_| {
        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
            "original C replacement character width",
        )
    })? - 1;
    let first = index::resolve_value(ops, &args[1], len)?;
    let last = index::resolve_value(ops, &args[2], len)?;
    if last < 0 || first > end || last < first {
        return Ok(index::IndexResult::Borrowed(args[0].clone()));
    }
    if version >= tcl_dialect::TclVersion::V9_0 {
        let first = usize::try_from(first.max(0)).map_err(|_| {
            tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "original C replacement prefix extent",
            )
        })?;
        let after = usize::try_from(last.min(end).saturating_add(1)).map_err(|_| {
            tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "original C replacement suffix extent",
            )
        })?;
        return replace_c_parsed_range_result(
            ops,
            &args[0],
            first,
            after - first,
            args.get(3),
            true,
        );
    }
    let units = if version == tcl_dialect::TclVersion::V8_4 {
        let units = initial_units.expect("reached original C84 Unicode");
        let snapshot = ops.native_object_snapshot(&args[0])?;
        if !matches!(snapshot.cache, tcl_syntax::native_object::NativeObjectCacheSnapshot::String {
            protocol: tcl_syntax::native_string::NativeStringProtocol::C(tcl_dialect::TclVersion::V8_4),
            unicode: Some(ref cached), ..
        } if std::rc::Rc::ptr_eq(cached, &units))
        {
            return Err(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "retired original C84 replacement Unicode backing",
            )
            .into());
        }
        units
    } else {
        ops.index_c_unicode_units(&args[0])?
    };
    let first = usize::try_from(first.max(0)).map_err(|_| {
        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
            "original C replacement prefix extent",
        )
    })?;
    let after = usize::try_from(last.saturating_add(1))
        .unwrap_or(usize::MAX)
        .min(units.len());
    let prefix =
        units
            .get(..first)
            .ok_or(tcl_syntax::value::ValueError::CommandProtocolUnavailable(
                "retired original C replacement prefix extent",
            ))?;
    let result = ops.index_c_unicode_result(prefix.into(), version)?;
    let reached = (|| -> Result<(), CmdError> {
        if let Some(replacement) = args.get(3) {
            ops.index_c_append_object(&result, replacement)?;
        }
        if after < units.len() {
            ops.index_c_append_unicode(&result, &units[after..])?;
        }
        Ok(())
    })();
    if let Err(first) = reached {
        ops.discard_owned_index_result(result);
        return Err(first);
    }
    Ok(index::IndexResult::Created(result))
}

/// `string replace string first last ?newstring?` — remove the characters in
/// `[first, last]` (inclusive), optionally inserting `newstring`. An empty or
/// inverted range leaves the string unchanged.
pub fn replace<O: NativeIndexOps>(
    ops: &mut O,
    args: &[O::Value],
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    index::run_index_result(ops, |ops| {
        if args.len() < 3 || args.len() > 4 {
            return Err(CmdError::wrong_args(
                "string replace string first last ?string?",
            ));
        }
        if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
            return replace_jim(ops, args);
        }
        if let Some(version) = ops.index_c_version() {
            return replace_c(ops, args, version);
        }
        let release = units::release(ops);
        let chars = units::characters(ops, &args[0], release)?;
        let len = chars.len();
        let end = i64::try_from(len).unwrap_or(i64::MAX) - 1;
        let first = index::resolve_value_with(ops, &args[1], len, numbers)?;
        let last = index::resolve_value_with(ops, &args[2], len, numbers)?;
        if last < 0 || first > end || last < first {
            return Ok(index::IndexResult::Borrowed(args[0].clone()));
        }
        let first = first.max(0);
        let last = last.min(end);
        let lo = usize::try_from(first).unwrap_or(0);
        let hi_excl = usize::try_from(last + 1).unwrap_or(0).min(len);
        let mut out = chars[..lo].to_vec();
        if let Some(new) = args.get(3) {
            out.extend(units::characters(ops, new, release)?);
        }
        out.extend_from_slice(&chars[hi_excl..]);
        Ok(index::IndexResult::Created(units::value(
            ops, &out, release,
        )))
    })
}

/// Replace an already parsed, bounded range through the original C9 producer.
/// The caller supplies the actual in-place flag; original native sharing decides
/// whether equal-sized binary replacement can reuse the subject header. This
/// entry supplies neither an index-parser result nor an entered `EvalObjv` role.
///
/// # Errors
/// A missing actual C9 producer, invalid reached range, original storage failure,
/// or the complete first Host refusal. Nonempty NULL-source binary allocation
/// is unavailable because its initial native payload is unspecified.
pub fn replace_c_parsed_range<O: NativeIndexOps>(
    ops: &mut O,
    subject: &O::Value,
    first: usize,
    count: usize,
    replacement: Option<&O::Value>,
    in_place: bool,
) -> Result<O::Value, CmdError> {
    index::run_index_result(ops, |ops| {
        replace_c_parsed_range_result(ops, subject, first, count, replacement, in_place)
    })
}

fn replace_c_parsed_range_result<O: NativeIndexOps>(
    ops: &mut O,
    subject: &O::Value,
    first: usize,
    count: usize,
    replacement: Option<&O::Value>,
    in_place: bool,
) -> Result<index::IndexResult<O::Value>, CmdError> {
    use tcl_syntax::value::ValueError;
    let version = ops
        .index_c_version()
        .filter(|version| *version >= tcl_dialect::TclVersion::V9_0)
        .ok_or(ValueError::CommandProtocolUnavailable(
            "original C9 parsed replacement producer",
        ))?;
    if replacement.is_none() && count == 0 {
        if in_place {
            return Ok(index::IndexResult::Borrowed(subject.clone()));
        }
        return ops
            .index_c_duplicate_original(subject)
            .map(index::IndexResult::Created);
    }
    let after = first
        .checked_add(count)
        .ok_or(ValueError::CommandProtocolUnavailable(
            "original C replacement range width",
        ))?;
    if let Some(bytes) = ops.index_c_pure_binary(subject)? {
        let prefix = bytes
            .get(..first)
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C binary prefix extent",
            ))?;
        let suffix = bytes
            .get(after..)
            .ok_or(ValueError::CommandProtocolUnavailable(
                "original C binary suffix extent",
            ))?;
        if let Some(replacement) = replacement {
            // naming.string.original-binary-replacement-direct-helper-sharing
            // docs/design/analysis/name-resolution-proofs/string-original-binary-replacement-direct-helper-sharing.md
            // Whole replacement returns the exact insertPtr before its getter.
            if first == 0 && after == bytes.len() {
                return Ok(index::IndexResult::Borrowed(replacement.clone()));
            }
            if let Some(insert) = ops.index_c_pure_binary(replacement)? {
                let capacity = prefix
                    .len()
                    .checked_add(insert.len())
                    .and_then(|length| length.checked_add(suffix.len()))
                    .ok_or(ValueError::CommandProtocolUnavailable(
                        "original C binary result width",
                    ))?;
                let mut result = Vec::with_capacity(capacity);
                result.extend_from_slice(prefix);
                result.extend_from_slice(&insert);
                result.extend_from_slice(suffix);
                if count == insert.len() && in_place && !ops.index_c_original_is_shared(subject)? {
                    ops.index_c_binary_splice(subject, result.into())?;
                    return Ok(index::IndexResult::Borrowed(subject.clone()));
                }
                return Ok(index::IndexResult::Created(
                    ops.index_c_binary_result(result.into())?,
                ));
            }
        } else {
            if !prefix.is_empty() || !suffix.is_empty() {
                // naming.string.original-binary-replacement-sharing-and-result-roles
                // docs/design/analysis/name-resolution-proofs/string-original-binary-replacement-sharing-and-result-roles.md
                // Nonzero NULL-source constructor storage is not initialised.
                // No recorded allocator bytes authenticate a deterministic producer.
                return Err(ValueError::CommandProtocolUnavailable(
                    "uninitialised original C binary replacement constructor",
                )
                .into());
            }
            return Ok(index::IndexResult::Created(
                ops.index_c_binary_result(std::rc::Rc::from([]))?,
            ));
        }
    }
    let units = ops.index_c_unicode_units(subject)?;
    let prefix = units
        .get(..first)
        .ok_or(ValueError::CommandProtocolUnavailable(
            "original C Unicode prefix extent",
        ))?;
    let suffix = units
        .get(after..)
        .ok_or(ValueError::CommandProtocolUnavailable(
            "original C Unicode suffix extent",
        ))?;
    let result = ops.index_c_unicode_result(prefix.into(), version)?;
    let reached = (|| -> Result<(), CmdError> {
        if let Some(replacement) = replacement {
            ops.index_c_append_object(&result, replacement)?;
        }
        if !suffix.is_empty() {
            ops.index_c_append_unicode(&result, suffix)?;
        }
        Ok(())
    })();
    if let Err(first) = reached {
        ops.discard_owned_index_result(result);
        return Err(first);
    }
    Ok(index::IndexResult::Created(result))
}

/// `string insert string index insertString` — insert `insertString` before the
/// character at `index`. `end` denotes the position *after* the last character
/// (so it appends); the index resolves against `len + 1`.
pub fn insert<O: NativeIndexOps>(
    ops: &mut O,
    args: &[O::Value],
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    index::run_created_index_result(ops, |ops| {
        let [s, idx, ins] = args else {
            return Err(CmdError::wrong_args(
                "string insert string index insertString",
            ));
        };
        let release = units::release(ops);
        let chars = units::characters(ops, s, release)?;
        let len = chars.len();
        let at = index::resolve_value_with(ops, idx, len + 1, numbers)?;
        let at = if at < 0 {
            0
        } else {
            usize::try_from(at).unwrap_or(len).min(len)
        };
        let mut out = chars[..at].to_vec();
        out.extend(units::characters(ops, ins, release)?);
        out.extend_from_slice(&chars[at..]);
        Ok(units::value(ops, &out, release))
    })
}

/// `string cat ?arg ...?` — concatenate the string reps of all arguments.
pub fn cat<O: ValueOps>(ops: &mut O, args: &[O::Value]) -> Result<O::Value, CmdError> {
    if let Some(original) = ops.native_jim_string_cat(args)? {
        return Ok(original);
    }
    // One value is its own concatenation, whatever type it holds.
    if let [value] = args {
        return Ok(value.clone());
    }
    let mut output = Vec::new();
    for value in args {
        output.extend_from_slice(&ops.native_string_bytes(value)?);
    }
    Ok(ops.new_bytes(&output))
}

/// The default `string trim` set — every Unicode space character plus NUL
/// (`tclDefaultTrimSet`, TIP #413).
const DEFAULT_TRIM_SET: &[char] = &[
    '\u{09}', '\u{0a}', '\u{0b}', '\u{0c}', '\u{0d}', ' ', '\u{00}', '\u{85}', '\u{a0}',
    '\u{1680}', '\u{180e}', '\u{2000}', '\u{2001}', '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}',
    '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200a}', '\u{200b}', '\u{2028}', '\u{2029}',
    '\u{202f}', '\u{205f}', '\u{2060}', '\u{3000}', '\u{feff}',
];

/// The characters `string trim` strips without a set of its own, as one
/// string (C's `tclDefaultTrimSet`, which the compiled trim pushes).
#[must_use]
pub fn default_trim_set() -> String {
    DEFAULT_TRIM_SET.iter().collect()
}

/// `string trim`/`trimleft`/`trimright` — strip `chars` (default the TIP #413
/// whitespace set) from the requested ends.
pub fn trim<O: ValueOps>(
    ops: &mut O,
    s: &O::Value,
    chars: Option<&O::Value>,
    left: bool,
    right: bool,
) -> Result<O::Value, CmdError> {
    if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
        let characters = if left {
            None
        } else {
            chars
                .map(|value| ops.native_string_bytes(value))
                .transpose()?
        };
        let string = tcl_syntax::raw_string::RawString::from_bytes(ops.native_string_bytes(s)?);
        let characters = if left {
            chars
                .map(|value| ops.native_string_bytes(value))
                .transpose()?
        } else {
            characters
        };
        let characters = tcl_syntax::raw_string::RawString::from_bytes(
            characters.unwrap_or_else(|| std::rc::Rc::from(&b" \t\n\r\0"[..])),
        );
        let plan = string.jim084_trim_plan(&characters, left, right);
        return Ok(ops.jim_string_trim_result(s, plan));
    }
    let version = match ops.string_character_model() {
        Some(tcl_dialect::StringCharacterModel::BmpCharsElseUtf8Bytes) => {
            Some(tcl_dialect::TclVersion::V8_4)
        }
        Some(tcl_dialect::StringCharacterModel::Utf16CodeUnits) => {
            Some(tcl_dialect::TclVersion::V8_6)
        }
        Some(tcl_dialect::StringCharacterModel::UnicodeScalars) => {
            Some(tcl_dialect::TclVersion::V9_0)
        }
        _ => None,
    };
    if let Some(version) = version {
        return native_trim::command_trim(ops, s, chars, version, left, right);
    }
    let string = ops.try_as_str(s)?.to_string();
    let custom = chars.map(|c| ops.try_as_str(c)).transpose()?;
    let custom: Option<Vec<char>> = custom.map(|c| c.chars().collect());
    let pred = |c: char| match &custom {
        Some(set) => set.contains(&c),
        None => DEFAULT_TRIM_SET.contains(&c),
    };
    let trimmed = match (left, right) {
        (true, true) => string.trim_matches(pred),
        (true, false) => string.trim_start_matches(pred),
        (false, true) => string.trim_end_matches(pred),
        (false, false) => string.as_str(),
    };
    Ok(ops.new_text(trimmed.to_string()))
}

/// `string first needleString haystackString ?startIndex?` — the character index
/// of the first occurrence of `needle` at or after `start` (default 0), or -1.
pub fn first<O: NativeIndexOps>(
    ops: &mut O,
    needle: &O::Value,
    haystack: &O::Value,
    start: Option<&O::Value>,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    index::run_created_index_result(ops, |ops| {
        if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
            let needle_count = ops.index_character_count(needle)?;
            let count = ops.index_character_count(haystack)?;
            let start = start
                .map(|value| index::resolve_value_with(ops, value, count, numbers))
                .transpose()?
                .unwrap_or(0)
                .max(0);
            let found = RawString::from_bytes(ops.index_operand_bytes(haystack)?).jim084_first(
                count,
                &RawString::from_bytes(ops.index_operand_bytes(needle)?),
                needle_count,
                usize::try_from(start).unwrap_or(usize::MAX),
            )?;
            return Ok(
                ops.new_int(found.map_or(-1, |index| i64::try_from(index).unwrap_or(i64::MAX)))
            );
        }
        let release = units::release(ops);
        let hay = units::characters(ops, haystack, release)?;
        let needle = units::characters(ops, needle, release)?;
        let start = match start {
            None => 0,
            Some(s) => {
                usize::try_from(index::resolve_value_with(ops, s, hay.len(), numbers)?.max(0))
                    .unwrap_or(0)
            }
        };
        if needle.is_empty() {
            return Ok(ops.new_int(-1));
        }
        let mut idx: i64 = -1;
        if needle.len() <= hay.len() {
            for i in start..=hay.len() - needle.len() {
                if hay[i..i + needle.len()] == needle[..] {
                    idx = i64::try_from(i).unwrap_or(i64::MAX);
                    break;
                }
            }
        }
        Ok(ops.new_int(idx))
    })
}

/// `string last needleString haystackString ?lastIndex?` — the character index of
/// the last occurrence ending at or before `lastIndex` (default end), or -1.
pub fn last<O: NativeIndexOps>(
    ops: &mut O,
    needle: &O::Value,
    haystack: &O::Value,
    last_index: Option<&O::Value>,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    index::run_created_index_result(ops, |ops| {
        if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
            let needle_count = ops.index_character_count(needle)?;
            let count = ops.index_character_count(haystack)?;
            let prefix = last_index
                .map(|value| index::resolve_value_with(ops, value, count, numbers))
                .transpose()?
                .unwrap_or_else(|| i64::try_from(count).unwrap_or(i64::MAX))
                .max(0);
            let found = RawString::from_bytes(ops.index_operand_bytes(haystack)?).jim084_last(
                usize::try_from(prefix).unwrap_or(usize::MAX),
                &RawString::from_bytes(ops.index_operand_bytes(needle)?),
                needle_count,
            )?;
            return Ok(
                ops.new_int(found.map_or(-1, |index| i64::try_from(index).unwrap_or(i64::MAX)))
            );
        }
        let release = units::release(ops);
        let hay = units::characters(ops, haystack, release)?;
        let needle = units::characters(ops, needle, release)?;
        let last: i64 = match last_index {
            None => i64::try_from(hay.len()).unwrap_or(i64::MAX) - 1,
            Some(s) => index::resolve_value_with(ops, s, hay.len(), numbers)?,
        };
        // An empty haystack can hold no non-empty needle — return -1 before the
        // clamp below, whose `saturating_sub(1)` would otherwise yield index 0 and
        // panic when the search slices `hay[0..needle.len()]` (e.g.
        // `string last a {} 0`).
        if needle.is_empty() || last < 0 || hay.is_empty() {
            return Ok(ops.new_int(-1));
        }
        let last = usize::try_from(last)
            .unwrap_or(0)
            .min(hay.len().saturating_sub(1));
        let mut idx: i64 = -1;
        // `needle.len() <= hay.len()` guards the `hay[i..i + needle.len()]` slice:
        // without it, an empty (or too-short) haystack with an explicit index
        // (`string last a "" 0`) drives `last` to 0, passes `last + 1 >= needle`,
        // and slices past the end. `string first` has the same guard.
        if needle.len() <= hay.len() && last + 1 >= needle.len() {
            let hi = last + 1 - needle.len();
            for i in (0..=hi).rev() {
                if hay[i..i + needle.len()] == needle[..] {
                    idx = i64::try_from(i).unwrap_or(i64::MAX);
                    break;
                }
            }
        }
        Ok(ops.new_int(idx))
    })
}

/// `string match ?-nocase? pattern string` — glob match, returning a boolean.
pub fn string_match<O: ValueOps>(ops: &mut O, args: &[O::Value]) -> Result<O::Value, CmdError> {
    if ops.string_character_model() == Some(tcl_dialect::StringCharacterModel::Jim084Utf8) {
        let (nocase, pattern, subject) = match args {
            [pattern, subject] => (false, pattern, subject),
            [option, pattern, subject]
                if {
                    let option = ops.as_bytes(option);
                    option.len() >= 2 && b"-nocase".starts_with(&option)
                } =>
            {
                (true, pattern, subject)
            }
            _ => {
                return Err(CmdError::wrong_args(
                    "string match ?-nocase? pattern string",
                ));
            }
        };
        let matched = RawString::from_bytes(ops.as_bytes(subject))
            .jim084_matches(&RawString::from_bytes(ops.as_bytes(pattern)), nocase)?;
        return Ok(ops.new_bool(matched));
    }
    let (nocase, pat, s) = match args {
        [p, s] => (false, p, s),
        [opt, p, s] if is_nocase(&ops.try_as_str(opt)?) => (true, p, s),
        // Three arguments whose first is not `-nocase` is a bad option, not a
        // wrong count (C's `StringMatchCmd`): `string match -bogus a b` and
        // `string match -- a a` both report `bad option "…": must be -nocase`
        // (string-11.x), since `--` is not an accepted option here.
        [opt, _, _] => {
            return Err(bad_nocase_option(ops, opt)?);
        }
        _ => {
            return Err(CmdError::wrong_args(
                "string match ?-nocase? pattern string",
            ));
        }
    };
    let matched = glob_match(ops, pat, s, nocase)?;
    Ok(ops.new_bool(matched))
}

/// Whether the C glob `pattern` matches `subject`, character by character.
///
/// # Errors
/// The host's refusal of an operand.
pub fn glob_match<O: ValueOps>(
    ops: &mut O,
    pattern: &O::Value,
    subject: &O::Value,
    nocase: bool,
) -> Result<bool, CmdError> {
    let release = units::release(ops);
    let (pattern, subject) = if ops.is_untyped_or_string(subject) {
        let subject = units::characters(ops, subject, release)?;
        (units::characters(ops, pattern, release)?, subject)
    } else {
        let pattern = units::decode(&ops.native_string_bytes(pattern)?, release);
        let subject = units::decode(&ops.native_string_bytes(subject)?, release);
        (pattern, subject)
    };
    Ok(tcl_syntax::glob::unit_case_match(
        &pattern, &subject, nocase,
    ))
}

/// The error for a word where only `-nocase` may stand.
fn bad_nocase_option<O: ValueOps>(ops: &mut O, option: &O::Value) -> Result<CmdError, CmdError> {
    let option = ops.try_as_str(option)?;
    Ok(CmdError::lookup_index(
        format!("bad option \"{option}\": must be -nocase"),
        "option",
        &option,
    ))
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
    let (nocase, pairs, text) = match args {
        [m, s] => (false, m, s),
        [opt, m, s] if is_nocase(&ops.try_as_str(opt)?) => (true, m, s),
        // Three arguments whose first is not `-nocase` is a bad option, not a
        // wrong count (C's `StringMapCmd`): `string map {a b} abba oops`
        // reports `bad option "a b"` (string-10.2).
        [opt, _, _] => {
            return Err(bad_nocase_option(ops, opt)?);
        }
        _ => return Err(CmdError::wrong_args("string map ?-nocase? charMap string")),
    };
    let items = ops.list_elements(pairs)?;
    if items.len() % 2 != 0 {
        return Err(CmdError::with_error_code(
            "char map list unbalanced",
            "TCL OPERATION MAP UNBALANCED",
        ));
    }
    // As `StringMapCmd`: an empty map leaves the value itself.
    if items.is_empty() {
        return Ok(text.clone());
    }
    let release = units::release(ops);
    let source = units::characters(ops, text, release)?;
    let mut map = Vec::with_capacity(items.len() / 2);
    for c in items.as_chunks::<2>().0 {
        // A lone key the value cannot hold leaves its replacement unread.
        let longest = (items.len() == 2).then_some(source.len());
        map.extend(MapPair::read(ops, &c[0], &c[1], longest, release)?);
    }
    let mapped = map_units(ops, &map, &source, nocase)?;
    Ok(units::value(ops, &mapped, release))
}

/// The one-pair, case-sensitive `string map` C compiles a two-element literal
/// map to (`INST_STR_MAP`).
///
/// # Errors
/// The host's refusal of an operand or of the result's size.
pub fn compiled_map<O: ValueOps>(
    ops: &mut O,
    from: &O::Value,
    to: &O::Value,
    text: &O::Value,
) -> Result<O::Value, CmdError> {
    let release = units::release(ops);
    let source = units::characters(ops, text, release)?;
    let map = MapPair::read(ops, from, to, Some(source.len()), release)?;
    let mapped = map_units(ops, map.as_slice(), &source, false)?;
    Ok(units::value(ops, &mapped, release))
}

/// One `key value` pair of a `string map`, with the value's size in bytes.
struct MapPair {
    from: Vec<u32>,
    to: Vec<u32>,
    to_size: usize,
}

impl MapPair {
    /// The pair, or none where its key is empty or longer than `longest`.
    fn read<O: ValueOps>(
        ops: &mut O,
        from: &O::Value,
        to: &O::Value,
        longest: Option<usize>,
        release: TclVersion,
    ) -> Result<Option<Self>, CmdError> {
        let from = units::characters(ops, from, release)?;
        if longest.is_some_and(|longest| from.is_empty() || from.len() > longest) {
            return Ok(None);
        }
        let characters = units::characters(ops, to, release)?;
        Ok(Some(Self {
            from,
            to: characters,
            to_size: ops.native_string_bytes(to)?.len(),
        }))
    }
}

/// `source` with the first key of `map` that matches at each position
/// replaced. An empty key never matches. Without case, keys match unit by
/// unit as C's `Tcl_UniCharNcasecmp` compares them.
fn map_units<O: ValueOps>(
    ops: &mut O,
    map: &[MapPair],
    source: &[u32],
    nocase: bool,
) -> Result<Vec<u32>, CmdError> {
    let folded = |units: &[u32]| {
        if nocase {
            units::lower(units)
        } else {
            units.to_vec()
        }
    };
    let keys: Vec<(Vec<u32>, &MapPair)> = map
        .iter()
        .filter(|pair| !pair.from.is_empty())
        .map(|pair| (folded(&pair.from), pair))
        .collect();
    let subject = folded(source);
    let limit = ops.value_size_limit();
    let mut out = Vec::with_capacity(source.len());
    let mut size = 0;
    let mut i = 0;
    while i < source.len() {
        let Some((key, pair)) = keys.iter().find(|(key, _)| subject[i..].starts_with(key)) else {
            size += char::from_u32(source[i]).map_or(3, char::len_utf8);
            out.push(source[i]);
            i += 1;
            continue;
        };
        out.extend_from_slice(&pair.to);
        size += pair.to_size;
        // A short key mapped to a long value multiplies the input, so the
        // limit is charged as the result grows.
        if limit.is_some_and(|limit| size as u64 > limit) {
            value_size::charge(ops, |_, _| size as u64)?;
        }
        i += key.len();
    }
    Ok(out)
}

/// Arity-check (`string ?chars?`) wrapper shared by the three `trim` arms.
fn trim_dispatch<O: NativeIndexOps>(
    ops: &mut O,
    rest: &[O::Value],
    usage: &str,
    left: bool,
    right: bool,
) -> Result<O::Value, CmdError> {
    match rest {
        [s] => trim(ops, s, None, left, right),
        [s, c] => trim(ops, s, Some(c), left, right),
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
/// bad index, …).
pub fn dispatch_canon<O: NativeIndexOps>(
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
        "bytelength" => {
            arity(1, "string bytelength string").or_else(|| Some(bytelength(ops, &rest[0])))
        }
        "length" => arity(1, "string length string").or_else(|| Some(length(ops, &rest[0]))),
        "index" => arity(2, "string index string charIndex")
            .or_else(|| Some(index(ops, &rest[0], &rest[1], numbers))),
        "range" => arity(3, "string range string first last")
            .or_else(|| Some(range(ops, &rest[0], &rest[1], &rest[2], numbers))),
        "reverse" => arity(1, "string reverse string").or_else(|| Some(reverse(ops, &rest[0]))),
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
pub fn word_bound<O: NativeIndexOps>(
    ops: &mut O,
    s: &O::Value,
    idx: &O::Value,
    start: bool,
    numbers: NumberSyntax,
) -> Result<O::Value, CmdError> {
    index::run_created_index_result(ops, |ops| {
        let release = units::release(ops);
        let chars = units::characters(ops, s, release)?;
        let index = index::resolve_value_with(ops, idx, chars.len(), numbers)?;
        let result = if start {
            word_start(&chars, index)
        } else {
            word_end(&chars, index)
        };
        Ok(ops.new_int(i64::try_from(result).unwrap_or(i64::MAX)))
    })
}

/// The start of the word containing (clamped) `index` — walk left over word
/// chars. A non-word char at `index` is its own word start.
fn word_start(chars: &[u32], index: i64) -> usize {
    let n = chars.len();
    if n == 0 {
        return 0;
    }
    let last = i64::try_from(n - 1).unwrap_or(i64::MAX);
    let i = index.min(last);
    if i <= 0 {
        return 0;
    }
    let i = usize::try_from(i).unwrap_or(0);
    if !is_word_char(chars[i]) {
        return i;
    }
    let mut j = i;
    while j > 0 && is_word_char(chars[j - 1]) {
        j -= 1;
    }
    j
}

/// The end (one past the last char) of the word containing (clamped) `index` —
/// walk right over word chars. A non-word char advances exactly one.
fn word_end(chars: &[u32], index: i64) -> usize {
    let n = chars.len();
    if index >= i64::try_from(n).unwrap_or(i64::MAX) {
        return n;
    }
    let i = usize::try_from(index.max(0)).unwrap_or(0);
    let mut cur = i;
    while cur < n && is_word_char(chars[cur]) {
        cur += 1;
    }
    if cur == i { cur + 1 } else { cur }
}

/// `Tcl_UniCharIsWordChar`: letters and decimal digits (approximated by
/// `char::is_alphanumeric`) plus connector punctuation.
fn is_word_char(unit: u32) -> bool {
    char::from_u32(unit).is_some_and(|c| c.is_alphanumeric() || is_connector_punct(c))
}

/// The Unicode connector-punctuation set Tcl treats as word characters
/// (underscore and friends).
fn is_connector_punct(c: char) -> bool {
    matches!(
        c,
        '\u{005F}'
            | '\u{203F}'
            | '\u{2040}'
            | '\u{2054}'
            | '\u{FE33}'
            | '\u{FE34}'
            | '\u{FE4D}'
            | '\u{FE4E}'
            | '\u{FE4F}'
            | '\u{FF3F}'
    )
}

/// [`dispatch_canon`] as `release`'s `string` runs `sub`: the usage `first`
/// and `last` give, whose words 8.4 names `subString string` and whose last
/// index 9.0 names `lastIndex`. Index words are read by the selected native
/// index policy of `ops`.
pub fn dispatch_canon_in<O: NativeIndexOps>(
    ops: &mut O,
    sub: &str,
    rest: &[O::Value],
    release: TclVersion,
) -> Option<Result<O::Value, CmdError>> {
    if matches!(sub, "first" | "last") && !matches!(rest.len(), 2 | 3) {
        let usage = match release {
            TclVersion::V8_4 => format!("string {sub} subString string ?startIndex?"),
            TclVersion::V9_0 | TclVersion::V9_1 if sub == "last" => {
                "string last needleString haystackString ?lastIndex?".to_owned()
            }
            _ => format!("string {sub} needleString haystackString ?startIndex?"),
        };
        return Some(Err(CmdError::wrong_args(&usage)));
    }
    dispatch_canon(ops, sub, rest, release.number_syntax())
}

/// Dispatch a `string` subcommand from the raw argument vector (`args[0]` is the
/// subcommand). Convenience over [`dispatch_canon`] for a runtime that does not
/// pre-resolve abbreviations; exact subcommand names only.
pub fn dispatch<O: NativeIndexOps>(
    ops: &mut O,
    args: &[O::Value],
    numbers: NumberSyntax,
) -> Option<Result<O::Value, CmdError>> {
    let sub = match ops.try_as_str(args.first()?) {
        Ok(sub) => sub,
        Err(error) => return Some(Err(error.into())),
    };
    dispatch_canon(ops, &sub, &args[1..], numbers)
}

#[cfg(test)]
mod tests;
