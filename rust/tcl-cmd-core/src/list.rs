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

#[path = "list/native_concat.rs"]
mod native_concat;

use crate::index::NativeIndexOps;
use tcl_dialect::TclVersion;
use tcl_syntax::value::ValueOps;

use crate::error::CmdError;
use crate::index::{self, IndexReading};
use crate::string::units;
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
/// C Tcl splits a lone index argument into an index *path*
/// (`lindex {{a b} c} {0 1}` → `b`); multiple arguments are each a single index.
/// Jim instead treats that operand as one safe-expression index.
/// Mirrors `Tcl_LindexObjCmd` (`TclLindexList`/`TclLindexFlat`).
pub fn lindex<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    idxs: &[O::Value],
) -> Result<O::Value, CmdError> {
    index::run_index_result(ops, |ops| lindex_result(ops, value, idxs))
}

fn lindex_result<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    idxs: &[O::Value],
) -> Result<index::IndexResult<O::Value>, CmdError> {
    if let Some(result) = ops.original_c_list_index(value, idxs, true)? {
        return Ok(result);
    }
    if ops
        .index_syntax()
        .is_some_and(|syntax| !syntax.lindex_argument_is_path())
    {
        return lindex_flat_result(ops, value, idxs);
    }
    let [only] = idxs else {
        return lindex_flat_result(ops, value, idxs);
    };
    let s = ops.index_unicode(only)?;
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
pub fn lindex_flat<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    idxs: &[O::Value],
) -> Result<O::Value, CmdError> {
    index::run_index_result(ops, |ops| lindex_flat_result(ops, value, idxs))
}

fn lindex_flat_result<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    idxs: &[O::Value],
) -> Result<index::IndexResult<O::Value>, CmdError> {
    if let Some(result) = ops.original_c_list_index(value, idxs, false)? {
        return Ok(result);
    }
    // Jim_ListIndices extracts every original coordinate before converting
    // any container: an index may also be the list or one of its members.
    if let Some(indices) = index::prepare_jim_indices(ops, &idxs.iter().collect::<Vec<_>>())? {
        let mut current = value.clone();
        for encoded in indices {
            let elements = ops.index_list_elements(&current)?;
            let at = index::resolve_jim_encoding(encoded, elements.len());
            let Some(member) = usize::try_from(at).ok().and_then(|at| elements.get(at)) else {
                return Ok(index::IndexResult::Created(ops.empty()));
            };
            current = member.clone();
        }
        return Ok(index::IndexResult::Borrowed(current));
    }
    let specs: Vec<_> = idxs
        .iter()
        .map(|i| ops.index_unicode(i))
        .collect::<Result<_, _>>()?;
    let specs: Vec<String> = specs.iter().map(ToString::to_string).collect();
    lindex_specs(ops, value, &specs)
}

/// Walk `specs` one level per index — the shared body of [`lindex`] and
/// [`lindex_flat`] (C's `TclLindexFlat` loop). An empty `specs` returns `value`
/// unchanged, which is how `lindex $l {}` yields the whole list.
fn lindex_specs<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    specs: &[String],
) -> Result<index::IndexResult<O::Value>, CmdError> {
    let mut cur = value.clone();
    for (k, spec) in specs.iter().enumerate() {
        let elems = ops.index_list_elements(&cur)?;
        let i = index::resolve_for_ops(ops, spec, elems.len())?;
        if let Some(i) = usize::try_from(i).ok().filter(|&i| i < elems.len()) {
            cur = elems[i].clone();
        } else {
            // C84 stops at an out-of-range index. Later C releases validate
            // remaining index formats even though navigation returns empty.
            if !ops
                .index_syntax()
                .is_some_and(|syntax| syntax.grammar == tcl_dialect::IndexGrammar::Tcl84)
            {
                for rest in &specs[k + 1..] {
                    index::resolve_for_ops(ops, rest, 0)?;
                }
            }
            return Ok(index::IndexResult::Created(ops.empty()));
        }
    }
    Ok(index::IndexResult::Borrowed(cur))
}

/// Resolve `(first, last)` parsed indices into a clamped `[lo, hi]`
/// inclusive range over a collection of `len` items, or `None` when the
/// range is empty (`first > last` after clamping `first` up to 0 and
/// `last` down to `len-1`).
#[must_use]
pub fn clamp_range(first: i64, last: i64, len: usize) -> Option<(usize, usize)> {
    let last_max = i64::try_from(len).ok()? - 1;
    let first = first.max(0);
    let last = last.min(last_max);
    if first > last {
        return None;
    }
    Some((usize::try_from(first).ok()?, usize::try_from(last).ok()?))
}

/// `lrange list first last` — the inclusive sublist, clamped.
pub fn lrange<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    first: &O::Value,
    last: &O::Value,
) -> Result<O::Value, CmdError> {
    index::run_index_result(ops, |ops| {
        if let Some(result) = ops.original_c_list_range(value, first, last)? {
            return Ok(result);
        }
        let created = (|| -> Result<O::Value, CmdError> {
            // Jim_ListRange prepares both originals before the list getter. C's
            // original ListIndex adapter keeps its independently selected chronology.
            let indices = index::prepare_jim_indices(ops, &[first, last])?;
            let elems = ops.index_list_elements(value)?;
            let len = elems.len();
            let (lo, hi) = if let Some(indices) = indices {
                (
                    index::resolve_jim_encoding(indices[0], len),
                    index::resolve_jim_encoding(indices[1], len),
                )
            } else {
                (
                    index::resolve_value(ops, first, len)?,
                    index::resolve_value(ops, last, len)?,
                )
            };
            let Some((lo, hi)) = clamp_range(lo, hi, len) else {
                return Ok(ops.new_list(Vec::new()));
            };
            Ok(ops.new_list(elems[lo..=hi].to_vec()))
        })()?;
        Ok(index::IndexResult::Created(created))
    })
}

/// `lreverse list`.
pub fn lreverse<O: ValueOps>(ops: &mut O, value: &O::Value) -> Result<O::Value, CmdError> {
    let mut elems = ops.list_elements(value)?;
    elems.reverse();
    Ok(ops.new_list(elems))
}

/// `lremove list ?index ...?`: `list` without the elements at `indices`, where
/// an index outside the list removes nothing.
pub fn lremove<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    indices: &[O::Value],
) -> Result<O::Value, CmdError> {
    let elements = ops.list_elements(value)?;
    if indices.is_empty() {
        return Ok(value.clone());
    }
    let mut removed = vec![false; elements.len()];
    for index in indices {
        let index = index::resolve_value(ops, index, elements.len())?;
        if let Some(slot) = usize::try_from(index)
            .ok()
            .and_then(|index| removed.get_mut(index))
        {
            *slot = true;
        }
    }
    let kept = elements
        .into_iter()
        .zip(removed)
        .filter_map(|(element, removed)| (!removed).then_some(element))
        .collect();
    Ok(ops.new_list(kept))
}

/// Return the selected command usage on an arity failure, before reading the count.
#[must_use]
pub fn lrepeat_usage_error(argc: usize, c_version: Option<TclVersion>) -> Option<&'static str> {
    if c_version == Some(TclVersion::V8_5) {
        (argc < 2).then_some("lrepeat positiveCount value ?value ...?")
    } else {
        (argc == 0).then_some("lrepeat count ?value ...?")
    }
}

/// Repeat an already selected sequence using the portable wide-count convention.
pub fn lrepeat<O: ValueOps>(
    ops: &mut O,
    count: &O::Value,
    values: &[O::Value],
) -> Result<O::Value, CmdError> {
    lrepeat_for_release(ops, count, values, None)
}

/// Repeat the original element handles under the selected C command's count rules.
pub fn lrepeat_for_release<O: ValueOps>(
    ops: &mut O,
    count: &O::Value,
    values: &[O::Value],
    c_version: Option<TclVersion>,
) -> Result<O::Value, CmdError> {
    let n = match c_version {
        Some(TclVersion::V8_5 | TclVersion::V8_6) => i64::from(ops.as_c_int(count)?),
        _ => ops.as_int(count)?,
    };
    if c_version == Some(TclVersion::V8_5) && n < 1 {
        return Err(CmdError::new("must have a count of at least 1"));
    }
    if n < 0 {
        return Err(CmdError::with_error_code(
            format!("bad count \"{n}\": must be integer >= 0"),
            "TCL OPERATION LREPEAT NEGARG",
        ));
    }
    if n == 0 || values.is_empty() {
        return Ok(ops.new_list(Vec::new()));
    }
    let n = usize::try_from(n).unwrap_or(0);
    value_size::charge(ops, |ops, cap| {
        let once = value_size::joined(ops, values, 1, cap);
        (once.saturating_add(1))
            .saturating_mul(n as u64)
            .saturating_sub(1)
    })?;
    let mut out = Vec::with_capacity(n.saturating_mul(values.len()));
    for _ in 0..n {
        out.extend(values.iter().cloned());
    }
    Ok(ops.new_list(out))
}

/// `linsert list index ?element ...?` — insert `elements` before `index`.
///
/// `index` is an **insertion index**: unlike `lindex`/`lrange`, `end` names the
/// position *after* the last element (`len`, not `len-1`) — so `linsert {a b}
/// end c` appends. Resolving against `len + 1` gives `end`/`end±N` that offset.
/// A bad index spec errors faithfully; an out-of-range result clamps to
/// `[0, len]`.
pub fn linsert<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    index: &O::Value,
    elements: &[O::Value],
) -> Result<O::Value, CmdError> {
    index::run_created_index_result(ops, |ops| {
        // Jim reaches the original coordinate before the container length.
        let prepared = index::prepare_jim_indices(ops, &[index])?;
        let mut elems = ops.index_list_elements(value)?;
        let len = elems.len();
        let at = match prepared {
            Some(indices) => index::resolve_jim_encoding(indices[0], len + 1),
            None => index::resolve_value(ops, index, len + 1)?,
        };
        let at = usize::try_from(at.max(0)).unwrap_or(0).min(len);
        for (k, e) in elements.iter().enumerate() {
            elems.insert(at + k, e.clone());
        }
        Ok(ops.new_list(elems))
    })
}

/// `lreplace list first last ?element ...?` — replace the inclusive range
/// `first..last` with `elements`.
///
/// `first`/`last` are element indices (`end` = `len-1`), clamped to the list;
/// `last < first` (or both past the end) makes this a pure insertion at `first`.
/// A bad index spec errors faithfully.
pub fn lreplace<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    first: &O::Value,
    last: &O::Value,
    elements: &[O::Value],
) -> Result<O::Value, CmdError> {
    lreplace_for(ops, value, first, last, elements, None)
}

/// [`lreplace`] as `release`'s command runs it: C8.4 and C8.5 refuse a
/// first index past the end of a non-empty list.
pub fn lreplace_for<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    first: &O::Value,
    last: &O::Value,
    elements: &[O::Value],
    release: Option<TclVersion>,
) -> Result<O::Value, CmdError> {
    let first_spec = first;
    index::run_created_index_result(ops, |ops| {
        let prepared = index::prepare_jim_indices(ops, &[first, last])?;
        let mut elems = ops.index_list_elements(value)?;
        let len = elems.len();
        let (first, last) = match prepared {
            Some(indices) => (
                index::resolve_jim_encoding(indices[0], len),
                index::resolve_jim_encoding(indices[1], len),
            ),
            None => (
                index::resolve_value(ops, first, len)?,
                index::resolve_value(ops, last, len)?,
            ),
        };
        if release.is_some_and(TclVersion::lreplace_first_past_end_raises)
            && len > 0
            && usize::try_from(first.max(0)).is_ok_and(|first| first >= len)
        {
            let mut message = b"list doesn't contain element ".to_vec();
            message.extend_from_slice(&ops.as_bytes(first_spec));
            return Err(CmdError::new_bytes(message));
        }
        let (lo, end) = replace_range(first, last, len);
        elems.splice(lo..end, elements.iter().cloned());
        Ok(ops.new_list(elems))
    })
}

/// `spec` read as one index of a level of `len` elements under `release`; a
/// reading the host's `long` decides takes `ops`'s answer.
fn index_under<O: NativeIndexOps>(
    ops: &mut O,
    spec: &str,
    len: usize,
    release: TclVersion,
) -> Result<i64, CmdError> {
    if ops
        .index_syntax()
        .is_some_and(|syntax| syntax.grammar == tcl_dialect::IndexGrammar::Jim)
    {
        return index::resolve_for_ops(ops, spec, len);
    }
    match index::read_under(spec, len, release) {
        IndexReading::At(index) => Ok(index),
        IndexReading::HostLong(index) if ops.reads_a_wide_long() => Ok(index),
        IndexReading::HostLong(_) | IndexReading::Bad | IndexReading::Unsure => {
            Err(index::bad_index_under(spec, release))
        }
    }
}

enum UpdateIndex<'a, V> {
    Original(&'a V),
    Text(String),
}
fn update_index_bytes<O: NativeIndexOps>(
    ops: &mut O,
    spec: &UpdateIndex<'_, O::Value>,
) -> Result<std::rc::Rc<[u8]>, CmdError> {
    match spec {
        UpdateIndex::Original(original) => ops.index_operand_bytes(original),
        UpdateIndex::Text(text) => Ok(std::rc::Rc::from(text.as_bytes())),
    }
}

/// The element `spec` names at a level of `len` elements for `lset`, which
/// from 8.6 may also name `len` itself, the element it appends; anything else
/// is out of range, worded as `release` words it.
fn lset_level<O: NativeIndexOps>(
    ops: &mut O,
    spec: &UpdateIndex<'_, O::Value>,
    len: usize,
    release: TclVersion,
    final_level: bool,
    prepared: Option<i32>,
) -> Result<usize, CmdError> {
    let jim = ops
        .index_syntax()
        .is_some_and(|syntax| syntax.grammar == tcl_dialect::IndexGrammar::Jim);
    let index = match (spec, prepared) {
        (_, Some(encoded)) => index::resolve_jim_encoding(encoded, len),
        (UpdateIndex::Original(original), None) => index::resolve_value(ops, original, len)?,
        (UpdateIndex::Text(text), None) => index_under(ops, text, len, release)?,
    };
    let limit = if !jim && release.lset_appends_at_length() {
        len + 1
    } else {
        len
    };
    match usize::try_from(index) {
        Ok(index) if index < limit => Ok(index),
        // Jim_ListSetIndex names an intermediate index; its final
        // ListSetIndex reports the list bound. Neither grants C errorCode.
        _ if jim && final_level => Err(CmdError::new("list index out of range")),
        _ if jim => {
            let bytes = update_index_bytes(ops, spec)?;
            let mut message = b"index \"".to_vec();
            message.extend_from_slice(tcl_core_types::c_string_extent(&bytes));
            message.extend_from_slice(b"\" out of range");
            Err(CmdError::new_bytes(message))
        }
        _ if release >= TclVersion::V9_0 => Err(CmdError::with_error_code(
            format!(
                "index \"{}\" out of range",
                String::from_utf8_lossy(&update_index_bytes(ops, spec)?)
            ),
            "TCL VALUE INDEX OUTOFRANGE",
        )),
        _ if release >= TclVersion::V8_6 => Err(CmdError::with_error_code(
            "list index out of range",
            "TCL OPERATION LSET BADINDEX",
        )),
        _ => Err(CmdError::new("list index out of range")),
    }
}

/// `lset listVar ?index …? newValue`'s new list (`TclLsetList` and
/// `TclLsetFlat`) as `release` computes it: with no index, `value` itself;
/// with one index argument, that word as one index where it reads as one,
/// otherwise the indices it lists (none again being `value`), otherwise the
/// word as one index after all, which then fails; with several, each one
/// index. Each index descends a level, read against that level's length, a
/// level that is not a list being its parse error; from 8.6 an index equal to
/// a level's length appends there, a deeper index descending into a new empty
/// list (`lset x 3 0 v` on `a {b1 b2} c` raises before 8.6 and gives
/// `a {b1 b2} c v` after).
///
/// # Errors
///
/// A level that is not a list, a bad index, or an index out of range, as
/// `release` words each.
pub fn lset<O: NativeIndexOps>(
    ops: &mut O,
    list: &O::Value,
    indices: &[O::Value],
    value: O::Value,
    release: TclVersion,
) -> Result<O::Value, CmdError> {
    index::run_index_result(ops, |ops| {
        let jim = ops
            .index_syntax()
            .is_some_and(|syntax| syntax.grammar == tcl_dialect::IndexGrammar::Jim);
        let path: Vec<UpdateIndex<'_, O::Value>> = if jim {
            indices.iter().map(UpdateIndex::Original).collect()
        } else {
            let path: Vec<String> = match indices {
                [] => Vec::new(),
                [only] => {
                    let text = ops.index_unicode(only)?.to_string();
                    if index::read_under(&text, 0, release) == IndexReading::Bad {
                        match tcl_syntax::list::split_list(&text) {
                            Ok(parts) => {
                                parts.iter().map(|part| part.as_ref().to_owned()).collect()
                            }
                            Err(_) => vec![text],
                        }
                    } else {
                        vec![text]
                    }
                }
                many => many
                    .iter()
                    .map(|spec| ops.index_unicode(spec).map(|text| text.to_string()))
                    .collect::<Result<_, _>>()?,
            };
            path.into_iter().map(UpdateIndex::Text).collect()
        };
        // Walk down without recursing, so a long path costs no native stack; a
        // level past an appended element is empty, and builds no value of its own.
        let mut levels: Vec<(Vec<O::Value>, usize)> = Vec::with_capacity(path.len());
        let mut current = Some(list.clone());
        for (ordinal, spec) in path.iter().enumerate() {
            // Jim_ListSetIndex prepares this original coordinate before this level.
            let prepared = match spec {
                UpdateIndex::Original(original) => ops.original_jim_index(original)?,
                UpdateIndex::Text(_) => None,
            };
            let elements = match &current {
                Some(level) => ops.index_list_elements(level)?,
                None => Vec::new(),
            };
            let at = lset_level(
                ops,
                spec,
                elements.len(),
                release,
                ordinal + 1 == path.len(),
                prepared,
            )?;
            current = elements.get(at).cloned();
            levels.push((elements, at));
        }
        let created = !levels.is_empty();
        let mut rebuilt = value;
        for (mut elements, at) in levels.into_iter().rev() {
            if at == elements.len() {
                elements.push(rebuilt);
            } else {
                elements[at] = rebuilt;
            }
            rebuilt = ops.new_list(elements);
        }
        Ok(if created {
            index::IndexResult::Created(rebuilt)
        } else {
            index::IndexResult::Borrowed(rebuilt)
        })
    })
}

/// `lpop listVar ?index …?`'s removed element and the list without it (from
/// 9.0): with no index the last element; otherwise each word one index — a
/// word that lists several is a bad index, not a path — descending a level
/// each, the last naming the element removed, every one in range.
///
/// # Errors
///
/// A level that is not a list, a bad index, or `index "X" out of range`.
pub fn lpop<O: NativeIndexOps>(
    ops: &mut O,
    list: &O::Value,
    indices: &[O::Value],
    release: TclVersion,
) -> Result<(O::Value, O::Value), CmdError> {
    let original = ops.enter_index_operation()?;
    let reached = (|ops: &mut O| {
        let path: Vec<UpdateIndex<'_, O::Value>> = if indices.is_empty() {
            vec![UpdateIndex::Text("end".to_owned())]
        } else if ops
            .index_syntax()
            .is_some_and(|syntax| syntax.grammar == tcl_dialect::IndexGrammar::Jim)
        {
            indices.iter().map(UpdateIndex::Original).collect()
        } else {
            indices
                .iter()
                .map(|spec| {
                    ops.index_unicode(spec)
                        .map(|text| UpdateIndex::Text(text.to_string()))
                })
                .collect::<Result<_, _>>()?
        };
        let mut levels: Vec<(Vec<O::Value>, usize)> = Vec::with_capacity(path.len());
        let mut current = list.clone();
        for spec in &path {
            let elements = ops.index_list_elements(&current)?;
            let index = match spec {
                UpdateIndex::Original(original) => {
                    index::resolve_value(ops, original, elements.len())?
                }
                UpdateIndex::Text(text) => index_under(ops, text, elements.len(), release)?,
            };
            let Some(at) = usize::try_from(index)
                .ok()
                .filter(|&at| at < elements.len())
            else {
                let bytes = update_index_bytes(ops, spec)?;
                let mut message = b"index \"".to_vec();
                message.extend_from_slice(&bytes);
                message.extend_from_slice(b"\" out of range");
                return Err(CmdError::with_error_code_bytes(
                    message,
                    b"TCL VALUE INDEX OUTOFRANGE".to_vec(),
                ));
            };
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
    })(ops);
    if let Err(first) = ops.check_index_operation(&original) {
        if let Ok((removed, rebuilt)) = reached {
            drop(removed);
            ops.discard_owned_index_result(rebuilt);
        }
        let _ = ops.check_index_operation(&original);
        return Err(first);
    }
    reached
}

/// `ledit listVar first last ?element …?`'s new list (from 9.0): the
/// [`lreplace`] of the list it holds, its indices read under `release`.
///
/// # Errors
///
/// The list's parse error, or a bad index.
pub fn ledit<O: NativeIndexOps>(
    ops: &mut O,
    value: &O::Value,
    first: &O::Value,
    last: &O::Value,
    elements: &[O::Value],
    release: TclVersion,
) -> Result<O::Value, CmdError> {
    index::run_created_index_result(ops, |ops| {
        let mut items = ops.index_list_elements(value)?;
        let len = items.len();
        let (first, last) = if ops
            .index_syntax()
            .is_some_and(|syntax| syntax.grammar == tcl_dialect::IndexGrammar::Jim)
        {
            (
                index::resolve_value(ops, first, len)?,
                index::resolve_value(ops, last, len)?,
            )
        } else {
            let (first, last) = (ops.index_unicode(first)?, ops.index_unicode(last)?);
            (
                index_under(ops, &first, len, release)?,
                index_under(ops, &last, len, release)?,
            )
        };
        let (lo, end) = replace_range(first, last, len);
        items.splice(lo..end, elements.iter().cloned());
        Ok(ops.new_list(items))
    })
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

/// `concat ?arg ...?` — trim each argument and join with single spaces, dropping
/// the args that are empty after trimming.
pub fn concat<O: ValueOps>(ops: &mut O, args: &[O::Value]) -> O::Value {
    let values: Vec<_> = args.iter().map(|value| ops.as_bytes(value)).collect();
    ops.new_bytes(&tcl_syntax::list::concat_bytes(
        values.iter().map(AsRef::as_ref),
    ))
}

/// Concatenate with the selected engine's representation protocol.
///
/// # Errors
/// An unknown concat policy or an invalid advertised list representation.
pub fn concat_selected<O: ValueOps>(ops: &mut O, args: &[O::Value]) -> Result<O::Value, CmdError> {
    native_concat::concatenate(ops, args)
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

/// Trim leading/trailing whitespace from one `concat` element, matching C's
/// `Tcl_ConcatObj` (`TclTrimLeft`/`TclTrimRight`). The right trim is
/// backslash-aware: a trailing whitespace byte escaped by an odd run of
/// backslashes (`\ `) is part of the element and kept, so `concat "a\ " b`
/// yields `a\  b` rather than `a b` (lreplace.test ledit-1.25). A leading
/// whitespace byte can never be escaped (the escaping `\` would precede it), so
/// the left trim is plain. Shared with the VM's inline `concatStk` opcode.
#[must_use]
pub fn trim_concat_element(s: &str) -> &str {
    tcl_syntax::list::trim_concat_element(s)
}

/// `join list ?joinString?` (default separator a single space).
pub fn join<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    sep: Option<&O::Value>,
) -> Result<O::Value, CmdError> {
    let sep = sep.map_or_else(|| std::rc::Rc::<[u8]>::from(&b" "[..]), |s| ops.as_bytes(s));
    let elems = ops.list_elements(value)?;
    value_size::charge(ops, |ops, cap| {
        value_size::joined(ops, &elems, sep.len() as u64, cap)
    })?;
    let mut output = Vec::new();
    for (position, element) in elems.iter().enumerate() {
        if position > 0 {
            output.extend_from_slice(&sep);
        }
        output.extend_from_slice(&ops.as_bytes(element));
    }
    Ok(ops.new_bytes(&output))
}

/// The characters `split` splits on by default: space, newline, tab and
/// carriage return, `Tcl_SplitObjCmd`'s `" \n\t\r"` — not the vertical tab or
/// the form feed, both of which `concat` trims (tclsh 8.4.20 to 9.1.0
/// split `"a\vb\fc d"` into two elements).
const SPLIT_WS: [u32; 4] = [b' ' as u32, b'\n' as u32, b'\t' as u32, b'\r' as u32];

/// `split string ?splitChars?` — split into a list. The default split set is
/// [`SPLIT_WS`]; an empty split set splits into individual characters.
pub fn split<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    chars: Option<&O::Value>,
) -> Result<O::Value, CmdError> {
    if let Some(result) = ops.native_split(value, chars)? {
        return Ok(result);
    }
    let release = units::release(ops);
    let string = units::decode(&ops.native_string_bytes(value)?, release);
    let set = match chars {
        Some(chars) => units::decode(&ops.native_string_bytes(chars)?, release),
        None => SPLIT_WS.to_vec(),
    };
    let pieces: Vec<&[u32]> = if string.is_empty() {
        // `split ""` is the empty list (not a single empty element).
        Vec::new()
    } else if set.is_empty() {
        string.chunks(1).collect()
    } else {
        string.split(|unit| set.contains(unit)).collect()
    };
    let values = pieces
        .into_iter()
        .map(|piece| units::value(ops, piece, release))
        .collect();
    Ok(ops.new_list(values))
}

/// An original byte slice and the empty-set character's actual reuse key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct C86SplitPart {
    pub bytes: std::ops::Range<usize>,
    pub reuse: Option<u32>,
}

/// Counted C86 split branches, without object, cache or execution authority.
pub fn plan_c86_split(
    source: &[u8],
    characters: &[u8],
) -> Result<Vec<C86SplitPart>, tcl_syntax::value::ValueError> {
    use tcl_syntax::{native_tcl_utf::NativeTclUtf, value::ValueError};
    let unavailable = || ValueError::CommandProtocolUnavailable("original C86 split extent");
    let mut parts = Vec::new();
    if source.is_empty() {
        return Ok(parts);
    }
    let policy = NativeTclUtf::for_version(TclVersion::V8_6);
    if characters.is_empty() {
        let mut at = 0;
        while at < source.len() {
            let unit = policy
                .decode_c86_ucs4(&source[at..])
                .ok_or_else(unavailable)?;
            let end = at
                .checked_add(unit.width)
                .filter(|&end| end <= source.len())
                .ok_or_else(unavailable)?;
            parts.push(C86SplitPart {
                bytes: at..end,
                reuse: Some(unit.value),
            });
            at = end;
        }
        return Ok(parts);
    }
    let mut start = 0;
    if characters.len() == 1 {
        // Counted raw zero as a one-byte delimiter would reach C's terminator
        // pointer beyond the owned extent; it is not an admitted input here.
        if characters[0] == 0 {
            return Err(unavailable());
        }
        while start < source.len() && source[start] != 0 {
            let end = source[start..]
                .iter()
                .position(|&byte| byte == 0)
                .map_or(source.len(), |at| start + at);
            let Some(at) = source[start..end]
                .iter()
                .position(|&byte| byte == characters[0])
            else {
                break;
            };
            let at = start + at;
            parts.push(C86SplitPart {
                bytes: start..at,
                reuse: None,
            });
            start = at + 1;
        }
    } else {
        let mut at = 0;
        let mut previous = None;
        let mut previous_character = None;
        while at < source.len() {
            let unit = policy
                .decode_unit(&source[at..], previous)
                .ok_or_else(unavailable)?;
            previous = Some(unit.value);
            let end = at
                .checked_add(unit.width)
                .filter(|&end| end <= source.len())
                .ok_or_else(unavailable)?;
            let mut character_at = 0;
            while character_at < characters.len() {
                let character = policy
                    .decode_unit(&characters[character_at..], previous_character)
                    .ok_or_else(unavailable)?;
                previous_character = Some(character.value);
                if unit.value == character.value {
                    parts.push(C86SplitPart {
                        bytes: start..at,
                        reuse: None,
                    });
                    start = end;
                    break;
                }
                character_at = character_at
                    .checked_add(character.width)
                    .filter(|&end| end <= characters.len())
                    .ok_or_else(unavailable)?;
            }
            at = end;
        }
    }
    parts.push(C86SplitPart {
        bytes: start..source.len(),
        reuse: None,
    });
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unicode-only fixture values whose lists use the shared list formatter.
    /// Byte construction requires the same bounded Unicode input domain.
    struct TextOps;

    impl crate::index::NativeIndexOps for TextOps {
        type IndexOperation = ();
        type IndexBinaryReceipt = ();
        type IndexKeyOwner = Self::Value;
        fn index_borrowed_key(
            &mut self,
            value: &Self::Value,
        ) -> Result<Self::Value, crate::CmdError> {
            Ok(value.clone())
        }
        fn index_created_key(
            &mut self,
            value: Self::Value,
        ) -> Result<Self::Value, crate::CmdError> {
            Ok(value)
        }
        fn index_key_value(owner: &Self::Value) -> &Self::Value {
            owner
        }
        fn index_hold_key_result(
            &mut self,
            owner: &Self::Value,
        ) -> Result<Self::Value, crate::CmdError> {
            Ok(owner.clone())
        }
        fn index_finish_held_key_result(
            &mut self,
            held: Self::Value,
        ) -> Result<crate::index::IndexResult<Self::Value>, crate::CmdError> {
            Ok(crate::index::IndexResult::Detached(held))
        }
        fn index_key_argument(
            &mut self,
            owner: &Self::Value,
        ) -> Result<Self::Value, crate::CmdError> {
            Ok(owner.clone())
        }
        fn index_key_result(
            &mut self,
            owner: &Self::Value,
            created: bool,
            ancestor: bool,
        ) -> Result<crate::index::IndexResult<Self::Value>, crate::CmdError> {
            Ok(if created {
                crate::index::IndexResult::Created(owner.clone())
            } else if ancestor {
                crate::index::IndexResult::Detached(owner.clone())
            } else {
                crate::index::IndexResult::Borrowed(owner.clone())
            })
        }
        fn enter_index_operation(&mut self) -> Result<(), crate::CmdError> {
            Ok(())
        }
        fn check_index_operation(&mut self, (): &()) -> Result<(), crate::CmdError> {
            Ok(())
        }
        fn retain_index_failure(&mut self, _error: &crate::CmdError) {
            // Pure neutral adapter has no interpreter first-cause owner.
        }
        fn discard_owned_index_result(&mut self, created: Self::Value) {
            drop(created);
        }
    }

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
        fn as_bytes(&mut self, v: &String) -> std::rc::Rc<[u8]> {
            std::rc::Rc::from(v.as_bytes())
        }
        fn new_bytes(&mut self, bytes: &[u8]) -> String {
            std::str::from_utf8(bytes)
                .expect("TextOps fixture requires Unicode input")
                .to_owned()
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
                        set.expect_err("raises").message().unwrap(),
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
            let got = split(&mut TextOps, &string.to_owned(), chars.as_ref())
                .expect("Unicode-only original split control succeeds");
            assert_eq!(got, expected, "split {string:?} {chars:?}");
        }
    }
}

#[cfg(test)]
mod c86_split_plan_tests {
    use super::plan_c86_split;

    fn hex(value: &str) -> Vec<u8> {
        value
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn counted_branches_match_all_18_actual_c86_raw_element_rows() {
        let rows = include_str!("../tests/data/native_split_c86/rows.tsv");
        let mut count = 0;
        for row in rows.lines() {
            let fields: Vec<_> = tcl_test_support::fixture::tsv_fields(row).collect();
            let source = hex(fields[3]);
            let characters = if fields[4] == "DEFAULT" {
                b" \n\t\r".to_vec()
            } else {
                hex(fields[4])
            };
            let parts = plan_c86_split(&source, &characters).unwrap();
            let expected: Vec<_> = if fields[5] == "0" {
                Vec::new()
            } else {
                fields[6].split(',').map(hex).collect()
            };
            let actual: Vec<_> = parts
                .iter()
                .map(|part| source[part.bytes.clone()].to_vec())
                .collect();
            assert_eq!(actual, expected, "{}", fields[0]);
            count += 1;
        }
        assert_eq!(count, 18);
    }

    #[test]
    fn unmeasured_raw_zero_delimiter_does_not_seek_beyond_owned_storage() {
        assert!(
            plan_c86_split(b"word", b"\0")
                .unwrap_err()
                .native_access_refusal()
                .is_some()
        );
        assert_eq!(
            plan_c86_split(b"", b"\0").unwrap(),
            [] as [super::C86SplitPart; 0]
        );
    }
}
