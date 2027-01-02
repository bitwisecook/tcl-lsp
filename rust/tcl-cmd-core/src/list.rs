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

//! Portable `list`-family command logic, generic over [`ValueOps`].
//!
//! The pure list operations — those that read/build list values without touching
//! interpreter variables — and the new list a list cell update (`lset`, `ledit`,
//! `lpop`) writes back, which each runtime reads from and stores into its own
//! variable. The other variable-mutating members (`lappend`, `lassign`) stay
//! per-runtime over the Family-B var store. Indices go through the shared
//! [`crate::index`] parser, so a malformed index spec raises `bad index` rather
//! than quietly yielding the empty string.
//!
//! [`ValueOps`]: tcl_syntax::value::ValueOps

use tcl_dialect::TclVersion;
use tcl_syntax::text::TclText;
use tcl_syntax::value::{ValueError, ValueOps};

use crate::error::CmdError;
use crate::index::{self, IndexReading};
use crate::value_size;

fn ilen(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// `list ?arg ...?` — a list of the arguments verbatim.
pub fn list<O: ValueOps>(ops: &mut O, args: &[O::Value]) -> O::Value {
    ops.new_list(args.to_vec())
}

/// `llength list`.
pub fn llength<O: ValueOps>(ops: &mut O, value: &O::Value) -> Result<O::Value, CmdError> {
    let n = ops.list_len(value)?;
    Ok(ops.new_int(ilen(n)))
}

/// The usage `lindex` gives under `release`: 8.4 and 8.5 spell its indices
/// `?index...?`.
#[must_use]
pub fn lindex_usage(release: TclVersion) -> &'static str {
    if release < TclVersion::V8_6 {
        "lindex list ?index...?"
    } else {
        "lindex list ?index ...?"
    }
}

/// `lindex list ?index ...?` — descend through each index; an out-of-range index
/// yields the empty string, a malformed index spec errors.
///
/// A lone index argument is itself split into an index *path*
/// (`lindex {{a b} c} {0 1}` → `b`); multiple arguments are each a single index.
/// Mirrors `Tcl_LindexObjCmd` (`TclLindexList`/`TclLindexFlat`).
pub fn lindex<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    idxs: &[O::Value],
) -> Result<O::Value, CmdError> {
    let [only] = idxs else {
        return lindex_flat(ops, value, idxs);
    };
    let s = ops.as_str(only);
    // A single index argument is an index *list* (`lindex $l {0 1}`). When it
    // is not a well-formed list (`lindex $l \{`), C falls back to treating it
    // as one index spec — which then fails as `bad index "{"`, not as a list
    // parse error (lindex-10.4).
    let specs: Vec<String> = tcl_syntax::list::split_list(&s).map_or_else(
        |_| vec![s.to_string()],
        |parts| parts.iter().map(|p| p.as_ref().to_string()).collect(),
    );
    lindex_specs(ops, value, &specs)
}

/// `TclLindexFlat` — `lindex` with every index already flattened, so each
/// element of `idxs` is exactly *one* index spec and is never re-split as an
/// index list. This is the core `INST_LIST_INDEX_MULTI` uses
/// (`tclExecute.c:4833-4858`) and the `lindex list i1 i2 …` argument form; the
/// `objc == 3` form goes through [`lindex`] (C's `TclLindexList`) instead.
///
/// # Errors
/// `bad index …` for a malformed spec, or the list-parse error of a level that
/// is not a well-formed list.
pub fn lindex_flat<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    idxs: &[O::Value],
) -> Result<O::Value, CmdError> {
    let specs: Vec<String> = idxs.iter().map(|i| ops.as_str(i).to_string()).collect();
    lindex_specs(ops, value, &specs)
}

/// Walk `specs` one level per index — the shared body of [`lindex`] and
/// [`lindex_flat`] (C's `TclLindexFlat` loop). An empty `specs` returns `value`
/// unchanged, which is how `lindex $l {}` yields the whole list.
fn lindex_specs<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    specs: &[String],
) -> Result<O::Value, CmdError> {
    let mut cur = value.clone();
    for (k, spec) in specs.iter().enumerate() {
        let elems = ops.list_elements(&cur)?;
        let i = index::resolve(spec, elems.len())?;
        if let Some(i) = usize::try_from(i).ok().filter(|&i| i < elems.len()) {
            cur = elems[i].clone();
        } else {
            // Out of range yields the empty result, but a *malformed* later
            // index is still an error — C parses every index before navigating,
            // so `lindex {} end foo` reports `bad index "foo"` (lindex-17.0).
            // The format check is length-independent.
            for rest in &specs[k + 1..] {
                index::resolve(rest, 0)?;
            }
            return Ok(ops.empty());
        }
    }
    Ok(cur)
}

/// `lrange list first last` — the inclusive sublist, clamped.
pub fn lrange<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    first: &O::Value,
    last: &O::Value,
) -> Result<O::Value, CmdError> {
    let elems = ops.list_elements(value)?;
    let len = elems.len();
    let lo = index::resolve(&ops.as_str(first), len)?;
    let hi = index::resolve(&ops.as_str(last), len)?;
    Ok(lrange_from_elements(ops, &elems, lo, hi))
}

/// Build the clamped, inclusive range after reading the list and both indices.
pub fn lrange_from_elements<O: ValueOps>(
    ops: &mut O,
    elems: &[O::Value],
    first: i64,
    last: i64,
) -> O::Value {
    let len = elems.len();
    let Ok(lo) = usize::try_from(first.max(0)) else {
        return ops.new_list(Vec::new());
    };
    if last < 0 || lo >= len {
        return ops.new_list(Vec::new());
    }
    let hi = usize::try_from(last).unwrap_or(usize::MAX).min(len - 1);
    if lo > hi {
        return ops.new_list(Vec::new());
    }
    ops.new_list(elems[lo..=hi].to_vec())
}

/// `lreverse list`.
pub fn lreverse<O: ValueOps>(ops: &mut O, value: &O::Value) -> Result<O::Value, CmdError> {
    let mut elems = ops.list_elements(value)?;
    elems.reverse();
    Ok(ops.new_list(elems))
}

/// `lremove list ?index ...?`: the list without the elements the indices name.
/// One outside the list names none.
///
/// # Errors
/// The list-parse error, or the first word that is no index.
pub fn lremove<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    indices: &[O::Value],
) -> Result<O::Value, CmdError> {
    let elems = ops.list_elements(value)?;
    let mut kept = vec![true; elems.len()];
    for index in indices {
        let spec = ops.as_str(index);
        let at = index::resolve_opt(&spec, elems.len()).ok_or_else(|| index::bad_index(&spec))?;
        if let Some(kept) = usize::try_from(at).ok().and_then(|at| kept.get_mut(at)) {
            *kept = false;
        }
    }
    if indices.is_empty() {
        return Ok(value.clone());
    }
    let left = elems
        .into_iter()
        .zip(kept)
        .filter_map(|(elem, kept)| kept.then_some(elem))
        .collect();
    Ok(ops.new_list(left))
}

/// The usage text for an `lrepeat` of `args` operands when they are too few.
#[must_use]
pub fn lrepeat_usage(args: usize, release: TclVersion) -> Option<&'static str> {
    if release < TclVersion::V8_6 {
        return (args < 2).then_some("lrepeat positiveCount value ?value ...?");
    }
    (args < 1).then_some("lrepeat count ?value ...?")
}

/// `lrepeat count ?value ...?` — `count` copies of the value sequence.
pub fn lrepeat<O: ValueOps>(
    ops: &mut O,
    count: &O::Value,
    values: &[O::Value],
    release: TclVersion,
) -> Result<O::Value, CmdError> {
    let n = if release < TclVersion::V9_0 {
        i64::from(index::read_c_int(ops, count, release)?)
    } else {
        ops.as_int(count).map_err(ValueError::of_int_read)?
    };
    if release < TclVersion::V8_6 && n < 1 {
        return Err(CmdError::new("must have a count of at least 1"));
    }
    if n < 0 {
        return Err(CmdError::with_error_code(
            format!("bad count \"{n}\": must be integer >= 0"),
            "TCL OPERATION LREPEAT NEGARG",
        ));
    }
    let n = usize::try_from(n).unwrap_or(0);
    if n == 0 || values.is_empty() {
        return Ok(ops.new_list(Vec::new()));
    }
    value_size::charge(ops, |ops, cap| {
        let once = value_size::joined(ops, values, 1, cap);
        (once.saturating_add(1))
            .saturating_mul(n as u64)
            .saturating_sub(1)
    })?;
    let most = list_length_limit(release);
    if n > most / values.len() {
        let message = if release < TclVersion::V9_1 {
            format!("max length of a Tcl list ({most} elements) exceeded")
        } else {
            format!("max length ({most}) of a Tcl list exceeded")
        };
        return Err(if release < TclVersion::V8_6 {
            CmdError::new(message)
        } else {
            CmdError::with_error_code(message, "TCL MEMORY")
        });
    }
    // C panics where its allocator refuses the list.
    let length = n * values.len();
    let mut out = Vec::new();
    out.try_reserve_exact(length).map_err(|_| {
        let bytes = length as u128 * 8 + 40;
        CmdError::with_error_code(
            format!("list creation failed: unable to alloc {bytes} bytes"),
            "TCL MEMORY",
        )
    })?;
    for _ in 0..n {
        out.extend(values.iter().cloned());
    }
    Ok(ops.new_list(out))
}

/// The most elements a list of `release` holds (`LIST_MAX`) on a 64-bit host.
fn list_length_limit(release: TclVersion) -> usize {
    if release >= TclVersion::V9_0 {
        (usize::MAX >> 1) / 8 - 5
    } else {
        536_870_909
    }
}

/// `linsert list index ?element ...?` — insert `elements` before `index`.
///
/// `index` is an **insertion index**: unlike `lindex`/`lrange`, `end` names the
/// position *after* the last element (`len`, not `len-1`) — so `linsert {a b}
/// end c` appends. Resolving against `len + 1` gives `end`/`end±N` that offset.
/// A bad index spec errors faithfully; an out-of-range result clamps to
/// `[0, len]`.
pub fn linsert<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    index: &O::Value,
    elements: &[O::Value],
) -> Result<O::Value, CmdError> {
    let mut elems = ops.list_elements(value)?;
    let len = elems.len();
    let at = index::resolve(&ops.as_str(index), len + 1)?;
    let at = usize::try_from(at.max(0)).unwrap_or(0).min(len);
    for (k, e) in elements.iter().enumerate() {
        elems.insert(at + k, e.clone());
    }
    Ok(ops.new_list(elems))
}

/// `lreplace list first last ?element ...?` — replace the inclusive range
/// `first..last` with `elements`.
///
/// `first`/`last` are element indices (`end` = `len-1`), clamped to the list;
/// `last < first` (or both past the end) makes this a pure insertion at `first`,
/// except where `release` refuses a `first` past the end of a non-empty list
/// ([`TclVersion::lreplace_refuses_first_past_end`]). A bad index spec errors
/// faithfully.
pub fn lreplace<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    first: &O::Value,
    last: &O::Value,
    elements: &[O::Value],
    release: TclVersion,
) -> Result<O::Value, CmdError> {
    let mut elems = ops.list_elements(value)?;
    let len = elems.len();
    let first_word = ops.as_str(first);
    let first = index::resolve(&first_word, len)?;
    let last = index::resolve(&ops.as_str(last), len)?;
    if let Some(refusal) = lreplace_first_refusal(&first_word, first, len, release) {
        return Err(refusal);
    }
    let (lo, end) = replace_range(first, last, len);
    elems.splice(lo..end, elements.iter().cloned());
    Ok(ops.new_list(elems))
}

/// The error `release`'s `lreplace` raises for a `first` index, spelt
/// `first_word` and read as `first`, of a list of `len` elements, or `None`
/// where it splices: 8.4 and 8.5 refuse a `first` past the end of a non-empty
/// list ([`TclVersion::lreplace_refuses_first_past_end`]), naming the word as
/// written and with no error code. The one owner of the rule, for the
/// command ([`lreplace`]) and for an engine's inline `lreplace` opcode alike.
#[must_use]
pub fn lreplace_first_refusal(
    first_word: &str,
    first: i64,
    len: usize,
    release: TclVersion,
) -> Option<CmdError> {
    (release.lreplace_refuses_first_past_end()
        && len > 0
        && usize::try_from(first).is_ok_and(|first| first >= len))
    .then(|| CmdError::new(format!("list doesn't contain element {first_word}")))
}

/// `spec` read as one index of a level of `len` elements under `release`; a
/// reading the host's `long` decides takes `ops`'s answer.
fn index_under<O: ValueOps>(
    ops: &mut O,
    spec: &str,
    len: usize,
    release: TclVersion,
) -> Result<i64, CmdError> {
    match index::read_under(spec, len, release) {
        IndexReading::At(index) => Ok(index),
        IndexReading::HostLong(index) if ops.reads_a_wide_long() => Ok(index),
        IndexReading::HostLong(_) | IndexReading::Bad | IndexReading::Unsure => {
            Err(index::bad_index_under(spec, release))
        }
    }
}

/// The element `spec` names at a level of `len` elements for `lset`, which
/// from 8.6 may also name `len` itself, the element it appends; anything else
/// is out of range, worded as `release` words it.
fn lset_level<O: ValueOps>(
    ops: &mut O,
    spec: &str,
    len: usize,
    release: TclVersion,
) -> Result<usize, CmdError> {
    let index = index_under(ops, spec, len, release)?;
    let limit = if release.lset_appends_at_length() {
        len + 1
    } else {
        len
    };
    match usize::try_from(index) {
        Ok(index) if index < limit => Ok(index),
        _ if release >= TclVersion::V9_0 => Err(CmdError::with_error_code(
            format!("index \"{spec}\" out of range"),
            "TCL VALUE INDEX OUTOFRANGE",
        )),
        _ if release >= TclVersion::V8_6 => Err(CmdError::with_error_code(
            "list index out of range",
            "TCL OPERATION LSET BADINDEX",
        )),
        _ => Err(CmdError::new("list index out of range")),
    }
}

/// Where `lset listVar ?index …? newValue` stores (`TclLsetList` and
/// `TclLsetFlat`) as `release` computes it, an index a level: with no index,
/// the value itself; with one index argument, that word as one index where it
/// reads as one, otherwise the indices it lists (none again being the value),
/// otherwise the word as one index after all, which then fails; with several,
/// each one index. Each index descends a level, read against that level's
/// length, a level that is not a list being its parse error; from 8.6 an index
/// equal to a level's length appends there, a deeper index descending into a
/// new empty list (`lset x 3 0 v` on `a {b1 b2} c` raises before 8.6 and gives
/// `a {b1 b2} c v` after).
///
/// # Errors
///
/// A level that is not a list, a bad index, or an index out of range, as
/// `release` words each.
pub fn lset_path<O: ValueOps>(
    ops: &mut O,
    list: &O::Value,
    indices: &[O::Value],
    release: TclVersion,
) -> Result<Vec<usize>, CmdError> {
    let path: Vec<String> = match indices {
        [] => Vec::new(),
        [only] => {
            let text = ops.as_str(only).to_string();
            if index::read_under(&text, 0, release) == IndexReading::Bad {
                match tcl_syntax::list::split_list(&text) {
                    Ok(parts) => parts.iter().map(|part| part.as_ref().to_owned()).collect(),
                    Err(_) => vec![text],
                }
            } else {
                vec![text]
            }
        }
        many => many
            .iter()
            .map(|spec| ops.as_str(spec).to_string())
            .collect(),
    };
    let mut current = Some(list.clone());
    let mut places = Vec::with_capacity(path.len());
    for (depth, spec) in path.iter().enumerate() {
        let len = match &current {
            Some(level) => ops.list_len(level)?,
            None => 0,
        };
        let at = lset_level(ops, spec, len, release)?;
        places.push(at);
        current = match current {
            Some(level) if depth + 1 < path.len() => ops.list_index(&level, at)?,
            _ => None,
        };
    }
    Ok(places)
}

/// `lset listVar ?index …? newValue`'s new list: `list` with `value` where
/// [`lset_path`] leads.
///
/// # Errors
///
/// As [`lset_path`].
pub fn lset<O: ValueOps>(
    ops: &mut O,
    list: &O::Value,
    indices: &[O::Value],
    value: O::Value,
    release: TclVersion,
) -> Result<O::Value, CmdError> {
    let path = lset_path(ops, list, indices, release)?;
    let mut list = list.clone();
    ops.set_list_element(&mut list, &path, value);
    Ok(list)
}

/// `lpop listVar ?index …?`'s removed element and the list without it (from
/// 9.0): with no index the last element; otherwise each word one index — a
/// word that lists several is a bad index, not a path — descending a level
/// each, the last naming the element removed, every one in range.
///
/// # Errors
///
/// A level that is not a list, a bad index, or `index "X" out of range`.
pub fn lpop<O: ValueOps>(
    ops: &mut O,
    list: &O::Value,
    indices: &[O::Value],
    release: TclVersion,
) -> Result<(O::Value, O::Value), CmdError> {
    let path: Vec<String> = if indices.is_empty() {
        vec!["end".to_owned()]
    } else {
        indices
            .iter()
            .map(|spec| ops.as_str(spec).to_string())
            .collect()
    };
    let mut levels: Vec<(Vec<O::Value>, usize)> = Vec::with_capacity(path.len());
    let mut current = list.clone();
    for spec in &path {
        let elements = ops.list_elements(&current)?;
        let index = index_under(ops, spec, elements.len(), release)?;
        let at = usize::try_from(index)
            .ok()
            .filter(|&at| at < elements.len())
            .ok_or_else(|| {
                CmdError::with_error_code(
                    format!("index \"{spec}\" out of range"),
                    "TCL VALUE INDEX OUTOFRANGE",
                )
            })?;
        current = elements[at].clone();
        levels.push((elements, at));
    }
    let (mut innermost, at) = levels.pop().expect("the path has at least one index");
    let removed = innermost.remove(at);
    let mut rebuilt = ops.new_list(innermost);
    for (mut elements, at) in levels.into_iter().rev() {
        elements[at] = rebuilt;
        rebuilt = ops.new_list(elements);
    }
    Ok((removed, rebuilt))
}

/// `ledit listVar first last ?element …?`'s new list (from 9.0): the
/// [`lreplace`] of the list it holds, its indices read under `release`.
///
/// # Errors
///
/// The list's parse error, or a bad index.
pub fn ledit<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    first: &O::Value,
    last: &O::Value,
    elements: &[O::Value],
    release: TclVersion,
) -> Result<O::Value, CmdError> {
    let mut items = ops.list_elements(value)?;
    let len = items.len();
    let (first, last) = (ops.as_str(first), ops.as_str(last));
    let first = index_under(ops, &first, len, release)?;
    let last = index_under(ops, &last, len, release)?;
    let (lo, end) = replace_range(first, last, len);
    items.splice(lo..end, elements.iter().cloned());
    Ok(ops.new_list(items))
}

/// The `lo..end` element range `lreplace` and `ledit` replace for `first` and
/// `last` over `len` elements: clamped to the list, and empty — an insertion
/// at `first` — where `last` is before it.
fn replace_range(first: i64, last: i64, len: usize) -> (usize, usize) {
    let lo = usize::try_from(first.max(0)).unwrap_or(0).min(len);
    let end = if last < 0 {
        lo
    } else {
        usize::try_from(last)
            .unwrap_or(0)
            .saturating_add(1)
            .clamp(lo, len)
    };
    (lo, end)
}

/// The ASCII whitespace Tcl trims/splits on (space, tab, newline, CR, VT, FF).
const TCL_WS: &[char] = &[' ', '\t', '\n', '\r', '\u{0b}', '\u{0c}'];

/// `concat ?arg ...?` — trim each argument and join with single spaces, dropping
/// the args that are empty after trimming.
///
/// # Errors
/// The value-size limit, when the result would be over it.
pub fn concat<O: ValueOps>(ops: &mut O, args: &[O::Value]) -> Result<O::Value, CmdError> {
    value_size::charge(ops, |ops, cap| value_size::joined(ops, args, 1, cap))?;
    let texts: Vec<String> = args.iter().map(|v| ops.as_str(v).to_string()).collect();
    Ok(ops.new_string(concat_strings(texts.iter().map(String::as_str))))
}

/// `parts` joined as `Tcl_ConcatObj` joins strings: each trimmed
/// ([`trim_concat_element`]), the empty ones dropped, the rest separated by
/// single spaces.
#[must_use]
pub fn concat_strings<'p>(parts: impl IntoIterator<Item = &'p str>) -> String {
    let mut joined = String::new();
    for part in parts {
        let part = trim_concat_element(part);
        if part.is_empty() {
            continue;
        }
        if !joined.is_empty() {
            joined.push(' ');
        }
        joined.push_str(part);
    }
    joined
}

/// Trim leading/trailing whitespace from one `concat` element, as C's
/// `Tcl_ConcatObj` does: trimming never exposes a final backslash, so when
/// the right trim leaves the element ending in `\` the first byte it took is
/// put back, however many backslashes precede it. `concat "a\ " b` is
/// `a\  b` (lreplace.test ledit-1.25) and `concat a {b\\   } c` is
/// `a b\\  c` (util.test util-4.3). Shared with the VM's inline `concatStk`
/// opcode.
#[must_use]
pub fn trim_concat_element(s: &str) -> &str {
    let is_ws = |c: char| TCL_WS.contains(&c);
    let left = s.trim_start_matches(is_ws);
    let trimmed = left.trim_end_matches(is_ws);
    if trimmed.len() < left.len() && trimmed.ends_with('\\') {
        &left[..=trimmed.len()]
    } else {
        trimmed
    }
}

/// `join list ?joinString?` (default separator a single space).
pub fn join<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    sep: Option<&O::Value>,
) -> Result<O::Value, CmdError> {
    let sep = sep.map_or_else(|| TclText::from(" "), |s| ops.as_text(s));
    let elems = ops.list_elements(value)?;
    value_size::charge(ops, |ops, cap| {
        value_size::joined(ops, &elems, sep.as_bytes().len() as u64, cap)
    })?;
    let mut bytes = Vec::new();
    for (i, element) in elems.iter().enumerate() {
        if i != 0 {
            bytes.extend_from_slice(sep.as_bytes());
        }
        bytes.extend_from_slice(ops.as_text(element).as_bytes());
    }
    Ok(ops.new_characters(TclText::from_bytes(bytes)))
}

/// The characters `split` splits on by default: space, newline, tab and
/// carriage return, `Tcl_SplitObjCmd`'s `" \n\t\r"` — not the vertical tab or
/// the form feed, which [`TCL_WS`] holds for `concat` (tclsh 8.4.20 to 9.1.0
/// split `"a\vb\fc d"` into two elements).
const SPLIT_WS: &[char] = &[' ', '\n', '\t', '\r'];

/// `split string ?splitChars?` — split into a list. The default split set is
/// [`SPLIT_WS`]; an empty split set splits into individual characters.
pub fn split<O: ValueOps>(ops: &mut O, value: &O::Value, chars: Option<&O::Value>) -> O::Value {
    split_with_model(
        ops,
        value,
        chars,
        tcl_dialect::StringCharacterModel::UnicodeScalars,
    )
}

/// Split a string, using the release's character model when the separator set
/// is empty. Tcl 8.6 keeps surrogate pairs together for that case.
pub fn split_with_model<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    chars: Option<&O::Value>,
    model: tcl_dialect::StringCharacterModel,
) -> O::Value {
    let string = ops.as_text(value);
    if string.as_bytes().is_empty() {
        return ops.new_list(Vec::new());
    }
    let set = chars.map(|c| ops.as_text(c));
    let pieces: Vec<TclText> = match set {
        Some(set) if set.as_bytes().is_empty() => {
            let units = if model == tcl_dialect::StringCharacterModel::BmpCharsElseUtf8Bytes {
                string.index_units(model)
            } else {
                string.codepoints().collect()
            };
            units
                .into_iter()
                .map(|point| TclText::from_codepoints([point]))
                .collect()
        }
        set => {
            // The string and the set are both read in the model's characters, so
            // a wide character of the set splits once for each part of it.
            let set: Vec<u32> = set.map_or_else(
                || SPLIT_WS.iter().copied().map(u32::from).collect(),
                |text| text.index_units(model),
            );
            let mut pieces = vec![Vec::new()];
            for point in string.codepoints() {
                let parts = if point > 0xFFFF {
                    TclText::from_codepoints([point]).index_units(model)
                } else {
                    vec![point]
                };
                if !parts.iter().any(|part| set.contains(part)) {
                    pieces.last_mut().expect("never empty").push(point);
                    continue;
                }
                for part in parts {
                    if set.contains(&part) {
                        pieces.push(Vec::new());
                    } else {
                        pieces.last_mut().expect("never empty").push(part);
                    }
                }
            }
            pieces.into_iter().map(TclText::from_codepoints).collect()
        }
    };
    let values = pieces
        .into_iter()
        .map(|piece| ops.new_text(piece))
        .collect();
    ops.new_list(values)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Text values whose lists render through the shared `Tcl_Merge` owner,
    /// as 8.5 to 9.1 render them.
    pub(crate) struct TextOps;

    impl ValueOps for TextOps {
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
            tcl_syntax::list::join_list(items.iter().map(String::as_str))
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
            tcl_syntax::list::split_list(v)
                .map(|elements| elements.iter().map(ToString::to_string).collect())
                .map_err(|error| tcl_syntax::value::ValueError::BadList(error.message().to_owned()))
        }
    }

    /// An index equal to a level's length appends from 8.6 and raises before
    /// it, at every level of the path (tclsh 8.4.20 to 9.1.0).
    #[test]
    fn lset_appends_at_a_levels_length_only_from_8_6() {
        let cases: &[(&str, &[&str], &str)] = &[
            ("a b c", &["3"], "a b c Z"),
            ("{a b c}", &["0", "3"], "{a b c Z}"),
            ("{a b c}", &["1", "0"], "{a b c} Z"),
            ("", &["0"], "Z"),
        ];
        for &(list, path, appended) in cases {
            let path: Vec<String> = path.iter().map(|&spec| spec.to_owned()).collect();
            for release in TclVersion::ALL {
                let set = lset(
                    &mut TextOps,
                    &list.to_owned(),
                    &path,
                    "Z".to_owned(),
                    release,
                );
                if release.lset_appends_at_length() {
                    assert_eq!(set.expect("appended"), appended, "{release:?} {list:?}");
                } else {
                    assert_eq!(
                        set.expect_err("raises").message(),
                        "list index out of range",
                        "{release:?} {list:?}"
                    );
                }
            }
        }
    }

    /// A runtime reads an index the host's `long` decides as C Tcl on the same
    /// host does: `lset x 18446744069414584321 Z` is `a Z c` on tclsh
    /// 8.4.20 and 8.5.19 where `long` is 64 bits, `bad index` where it is 32,
    /// and `bad index` on 8.6.18 everywhere.
    #[test]
    fn a_runtime_reads_an_index_the_hosts_long_decides_as_its_host() {
        let list = "a b c".to_owned();
        let index = ["18446744069414584321".to_owned()];
        for release in [TclVersion::V8_4, TclVersion::V8_5] {
            let set = lset(&mut TextOps, &list, &index, "Z".to_owned(), release);
            if tcl_syntax::value::host_long_is_wide() {
                assert_eq!(set.expect("written"), "a Z c");
            } else {
                assert!(set.is_err());
            }
        }
        assert!(
            lset(
                &mut TextOps,
                &list,
                &index,
                "Z".to_owned(),
                TclVersion::V8_6
            )
            .is_err()
        );
    }

    /// Each `split` as tclsh 8.5.19 to 9.1.0 give it (8.4.20 too, which
    /// renders a leading `#` unquoted).
    #[test]
    fn split_splits_as_tclsh_splits() {
        let cases: &[(&str, Option<&str>, &str)] = &[
            ("a b c", None, "a b c"),
            (" a  b ", None, "{} a {} b {}"),
            ("a\tb\nc\rd", None, "a b c d"),
            ("a\u{b}b\u{c}c d", None, "{a\u{b}b\u{c}c} d"),
            ("", None, ""),
            (" ", None, "{} {}"),
            ("a,b,,c", None, "a,b,,c"),
            ("{a} b", None, "{{a}} b"),
            ("a\\ b", None, "a\\\\ b"),
            ("\"x\" y", None, "{\"x\"} y"),
            ("#a b", None, "{#a} b"),
            ("a,b,,c", Some(","), "a b {} c"),
            ("abc", Some(""), "a b c"),
            ("a.b-c", Some(".-"), "a b c"),
            ("a  b", Some(" "), "a {} b"),
            ("", Some(","), ""),
            ("a,b", Some(""), "a , b"),
            (",a,", Some(","), "{} a {}"),
            ("abc", Some("abc"), "{} {} {} {}"),
            ("a{b}c", Some("{}"), "a b c"),
        ];
        for &(string, chars, expected) in cases {
            let chars = chars.map(str::to_owned);
            let got = split(&mut TextOps, &string.to_owned(), chars.as_ref());
            assert_eq!(got, expected, "split {string:?} {chars:?}");
        }
    }

    /// `concat` as 8.4 to 9.1 run it (util.test util-4.1 to 4.5, and the
    /// tab and even-run shapes tclsh gives the same on every release).
    #[test]
    fn concat_restores_one_byte_after_a_trailing_backslash() {
        let cases: &[(&[&str], &str)] = &[
            (&["a", "b\\ ", "c"], "a b\\  c"),
            (&["a", "b\\   ", "c"], "a b\\  c"),
            (&["a", "b\\\\   ", "c"], "a b\\\\  c"),
            (&["a", "b\\\\ ", "c"], "a b\\\\  c"),
            (&["a", "b\\\\\\ ", "c"], "a b\\\\\\  c"),
            (&["a", "b\\\t\t", "c"], "a b\\\t c"),
            (&["a", "b ", "c"], "a b c"),
            (&["a", " ", "c"], "a c"),
            (&["  a b  ", "  c  "], "a b c"),
            (&["\\"], "\\"),
        ];
        for &(parts, expected) in cases {
            assert_eq!(
                concat_strings(parts.iter().copied()),
                expected,
                "concat {parts:?}"
            );
        }
    }
}
