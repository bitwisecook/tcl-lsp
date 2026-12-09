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

//! `lsort` — list sort, shared over [`ValueOps`](tcl_syntax::value::ValueOps)
//! and a `-command` comparator callback.
//!
//! Implements the behaviour of C's `Tcl_LsortObjCmd` (`tclCmdIL.c`): the option set
//! (`-ascii`/`-dictionary`/`-integer`/`-real`/`-nocase`, `-increasing`/
//! `-decreasing`, `-unique`, `-indices`, `-index` *path*, `-stride`, `-command`),
//! the up-front numeric-key validation, mode-aware `-unique`, and the stride /
//! `-indices` result shapes. The non-command comparison is the shared
//! [`crate::sort`] core.
//!
//! `-command` evaluates a user Tcl proc per comparison (Family-B), so — like
//! `lseq`'s expression edge — it is split out: [`prepare`] does everything that
//! needs `ValueOps` (option parse, key extraction, and, for the non-command
//! modes, the whole sort+build), returning either the finished list or a
//! [`CommandJob`]; [`sort_command`] then runs the stable merge sort over the
//! adapter's comparator **without** `ValueOps` (so the interp the comparator
//! evaluates against isn't double-borrowed); [`build_command`] builds the result
//! with `ValueOps` afterwards. Three sequential calls, no borrow conflict.
//!
//! Semantics follow tclsh 9.0.

use std::cmp::Ordering;

use tcl_dialect::TclVersion;
use tcl_syntax::list::split_list;
use tcl_syntax::value::{ValueError, ValueOps};

use crate::index;
use crate::prefix::OptionTable;
use crate::sort::{self, SortMode};

// C's `switches[]` in `Tcl_LsortObjCmd` (`tclCmdIL.c`) for each release,
// resolved with abbreviations allowed (flags 0), so `lsort -uniq …`/`lsort
// -decr …` work like tclsh and a shared prefix (`-d`, `-in`, the empty word)
// is an ambiguous option. `-indices` and `-nocase` arrive in 8.5, `-stride`
// in 8.6.
const OPT_NAMES_8_4: [&str; 9] = [
    "-ascii",
    "-command",
    "-decreasing",
    "-dictionary",
    "-increasing",
    "-index",
    "-integer",
    "-real",
    "-unique",
];
const OPT_NAMES_8_5: [&str; 11] = [
    "-ascii",
    "-command",
    "-decreasing",
    "-dictionary",
    "-increasing",
    "-index",
    "-indices",
    "-integer",
    "-nocase",
    "-real",
    "-unique",
];
const OPT_NAMES: [&str; 12] = [
    "-ascii",
    "-command",
    "-decreasing",
    "-dictionary",
    "-increasing",
    "-index",
    "-indices",
    "-integer",
    "-nocase",
    "-real",
    "-stride",
    "-unique",
];
const OPTIONS_8_4: OptionTable<'static> = OptionTable::abbreviating("option", &OPT_NAMES_8_4);
const OPTIONS_8_5: OptionTable<'static> = OptionTable::abbreviating("option", &OPT_NAMES_8_5);
const OPTIONS: OptionTable<'static> = OptionTable::abbreviating("option", &OPT_NAMES);

/// The option names `lsort` accepts under `release`, in C's table order.
#[must_use]
pub fn option_names(release: TclVersion) -> &'static [&'static str] {
    options(release).names()
}

/// The `lsort` option table for `release`.
fn options(release: TclVersion) -> &'static OptionTable<'static> {
    if release < TclVersion::V8_5 {
        &OPTIONS_8_4
    } else if release < TclVersion::V8_6 {
        &OPTIONS_8_5
    } else {
        &OPTIONS
    }
}

/// An `lsort` failure: the message, and the `-errorcode` C sets where this
/// core knows it.
pub struct LsortError {
    pub message: Vec<u8>,
    pub code: Option<&'static [u8]>,
}

impl LsortError {
    fn msg(m: impl Into<Vec<u8>>) -> Self {
        Self {
            message: m.into(),
            code: None,
        }
    }
    fn coded(m: impl Into<Vec<u8>>, code: &'static [u8]) -> Self {
        Self {
            message: m.into(),
            code: Some(code),
        }
    }
}

/// A failed integer read keeps the code the shared value seam carries.
impl From<ValueError> for LsortError {
    fn from(error: ValueError) -> Self {
        Self {
            message: error.message().into_bytes(),
            code: error.error_code().map(str::as_bytes),
        }
    }
}

/// A failed `-index` step keeps the code the shared index owner sets.
impl From<index::IndexPathError> for LsortError {
    fn from(error: index::IndexPathError) -> Self {
        Self {
            message: error.message,
            code: error.code,
        }
    }
}

const BADSTRIDE: &[u8] = b"TCL OPERATION LSORT BADSTRIDE";

fn not_real(s: &[u8]) -> LsortError {
    let mut m = b"expected floating-point number but got \"".to_vec();
    m.extend_from_slice(s);
    m.push(b'"');
    LsortError::coded(m, b"TCL VALUE NUMBER")
}

/// The outcome of [`prepare`].
pub enum Lsort<V> {
    /// A non-`-command` sort: the finished result list.
    Done(V),
    /// A `-command` sort: hand to [`sort_command`] then [`build_command`].
    Command(CommandJob<V>),
}

/// A prepared `-command` sort: the decorated items (group base + the key element
/// passed to the comparator) plus everything [`build_command`] needs.
pub struct CommandJob<V> {
    /// `(group base, key element)` per logical element, in input order.
    pub items: Vec<(usize, V)>,
    /// The flat source list elements.
    elems: Vec<V>,
    /// `-increasing` (vs `-decreasing`).
    pub increasing: bool,
    unique: bool,
    group: usize,
    indices_out: bool,
    /// The `-command` prefix value (the adapter's comparator evaluates it).
    pub cmd_prefix: V,
}

/// Parse + key-extract (and, for the non-command modes, fully sort+build).
///
/// # Errors
/// Option/index/coercion errors as a [`LsortError`].
// `too_many_lines`: option scan + key extraction + sort/build in one pass, mirrors
// Tcl_LsortObjCmd. The `-stride`/`-index` values are validated `>= 2` / `>= 0`
// before the `as usize` casts, so the truncation/sign-loss allows are safe here.
#[allow(clippy::too_many_lines)]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn prepare<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    release: TclVersion,
) -> Result<Lsort<O::Value>, LsortError> {
    if args.is_empty() {
        return Err(LsortError::msg(
            "wrong # args: should be \"lsort ?-option value ...? list\"",
        ));
    }
    let mut mode = SortMode::Ascii;
    let mut command = false;
    let (mut nocase, mut increasing, mut unique, mut indices_out) = (false, true, false, false);
    let mut group = 1usize;
    let mut index_path: Vec<Vec<u8>> = Vec::new();
    let mut cmd_prefix: Option<O::Value> = None;

    let last = args.len() - 1; // the list
    let table = options(release);
    let mut i = 0;
    while i < last {
        let opt = ops.as_bytes(&args[i]);
        match table.names()[table.index_of(&opt).map_err(LsortError::msg)?] {
            "-ascii" => mode = SortMode::Ascii,
            "-dictionary" => mode = SortMode::Dictionary,
            "-integer" => mode = SortMode::Integer,
            "-real" => mode = SortMode::Real,
            "-nocase" => nocase = true,
            "-increasing" => increasing = true,
            "-decreasing" => increasing = false,
            "-indices" => indices_out = true,
            "-index" => {
                if i + 1 >= last {
                    return Err(needs_value(b"-index", b"list index"));
                }
                index_path = split_index(&ops.as_bytes(&args[i + 1]))?;
                index::check_index_path(&index_path)?;
                i += 1;
            }
            "-stride" => {
                if i + 1 >= last {
                    return Err(needs_value(b"-stride", b"stride length"));
                }
                match ops.as_int(&args[i + 1])? {
                    w if w >= 2 => group = usize::try_from(w).unwrap_or(usize::MAX),
                    _ => {
                        return Err(LsortError::coded(
                            "stride length must be at least 2",
                            BADSTRIDE,
                        ));
                    }
                }
                i += 1;
            }
            "-command" => {
                if i + 1 >= last {
                    return Err(needs_value(b"-command", b"comparison command"));
                }
                command = true;
                cmd_prefix = Some(args[i + 1].clone());
                i += 1;
            }
            "-unique" => unique = true,
            _ => unreachable!("the option table is closed"),
        }
        i += 1;
    }

    let elems = ops
        .list_elements(&args[last])
        .map_err(|e| LsortError::msg(e.message()))?;
    let len = elems.len();
    if len == 0 {
        return Ok(Lsort::Done(ops.new_list(Vec::new())));
    }

    // -stride groups the flat list; the leading -index value (default 0) picks
    // the key element within each group, the rest of the path applies within it.
    let mut group_offset = 0usize;
    let mut key_path: &[Vec<u8>] = &index_path;
    if group > 1 {
        if len % group != 0 {
            return Err(LsortError::coded(
                "list size must be a multiple of the stride length",
                BADSTRIDE,
            ));
        }
        if !index_path.is_empty() {
            match index::resolve_opt(&String::from_utf8_lossy(&index_path[0]), group) {
                Some(g) if g >= 0 && (g as usize) < group => group_offset = g as usize,
                _ => {
                    return Err(LsortError::coded(
                        "when used with \"-stride\", the leading \"-index\" value must be within the group",
                        b"TCL OPERATION LSORT BADINDEX",
                    ));
                }
            }
            key_path = &index_path[1..];
        }
    }
    let logical = len / group;

    if command {
        // Extract the key *values* (the comparator receives them); the merge sort
        // happens in `sort_command` over the adapter's callback.
        let mut items: Vec<(usize, O::Value)> = Vec::with_capacity(logical);
        for l in 0..logical {
            let base = l * group;
            let key = index::drill(ops, &elems[base + group_offset], key_path, release)?;
            items.push((base, key));
        }
        return Ok(Lsort::Command(CommandJob {
            items,
            elems,
            increasing,
            unique,
            group,
            indices_out,
            cmd_prefix: cmd_prefix.expect("set with -command"),
        }));
    }

    // Non-command: extract the keys, read each as its mode's type, sort,
    // unique, build. A numeric key sorts by its typed read, which widens a
    // held integer rather than reading its spelling (8.4 and 8.5 spell a
    // held `INT64_MIN` `-8`).
    let mut keys: Vec<(usize, O::Value)> = Vec::with_capacity(logical);
    let mut ints: Vec<i64> = Vec::new();
    for l in 0..logical {
        let base = l * group;
        let key = index::drill(ops, &elems[base + group_offset], key_path, release)?;
        // An `-integer` key is a wide read: a beyond-wide one is C's overflow.
        if mode == SortMode::Integer {
            ints.push(ops.as_int(&key)?);
        }
        keys.push((base, key));
    }
    let bases = match mode {
        SortMode::Integer => {
            let items = keys.iter().map(|(base, _)| *base).zip(ints).collect();
            sorted_bases(items, increasing, unique, i64::cmp)
        }
        SortMode::Real => {
            // Validated up front (Tcl errors on the first non-number), after
            // every key is extracted.
            let mut items = Vec::with_capacity(keys.len());
            for (base, key) in &keys {
                items.push((*base, real_key(ops, key)?));
            }
            sorted_bases(items, increasing, unique, |a: &f64, b: &f64| {
                a.partial_cmp(b).unwrap_or(Ordering::Equal)
            })
        }
        SortMode::Ascii | SortMode::Dictionary => {
            let items = keys
                .iter()
                .map(|(base, key)| (*base, ops.as_bytes(key).to_vec()))
                .collect();
            sorted_bases(items, increasing, unique, |a: &Vec<u8>, b: &Vec<u8>| {
                sort::key_compare(mode, nocase, a, b)
            })
        }
    };
    Ok(Lsort::Done(build_result(
        ops,
        &bases,
        &elems,
        group,
        indices_out,
    )))
}

/// A `-real` key's double: its typed read (`Tcl_GetDoubleFromObj`), whose
/// range refusal stands (8.4 refuses the spelling `1e-320`, not the double a
/// computation holds). A spelling the read refuses otherwise sorts as the
/// float it parses as, or is the not-a-number error.
fn real_key<O: ValueOps>(ops: &mut O, key: &O::Value) -> Result<f64, LsortError> {
    match ops.as_double(key) {
        Ok(f) => Ok(f),
        Err(error @ ValueError::FloatRange(..)) => Err(error.into()),
        Err(_) => {
            let spelling = ops.as_bytes(key);
            sort::parse_real(&spelling).ok_or_else(|| not_real(&spelling))
        }
    }
}

/// Sort `items` by `cmp` (stable), then `-unique` keeping the *last* of each
/// equal run (C's `MergeLists` keeps the right element), so two inputs that
/// compare equal but render differently yield the later one — `lsort -nocase
/// -unique {A a}` → `a`, `lsort -integer -unique {01 1}` → `1`. Returns each
/// survivor's base index.
fn sorted_bases<K>(
    mut items: Vec<(usize, K)>,
    increasing: bool,
    unique: bool,
    cmp: impl Fn(&K, &K) -> Ordering,
) -> Vec<usize> {
    items.sort_by(|a, b| {
        let ord = cmp(&a.1, &b.1);
        if increasing { ord } else { ord.reverse() }
    });
    if !unique {
        return items.into_iter().map(|(base, _)| base).collect();
    }
    let mut deduped: Vec<(usize, K)> = Vec::with_capacity(items.len());
    for it in items {
        if let Some(prev) = deduped.last()
            && cmp(&prev.1, &it.1).is_eq()
        {
            deduped.pop();
        }
        deduped.push(it);
    }
    deduped.into_iter().map(|(base, _)| base).collect()
}

/// Run the `-command` stable merge sort over `cmp` (which returns the comparison
/// sign `<0`/`0`/`>0`), then mode-aware `-unique`. Pure + callback — no
/// `ValueOps`, so the interp the comparator evaluates against isn't borrowed
/// here.
///
/// # Errors
/// Propagates the comparator's error `E` (e.g. a non-integer result, or the
/// script itself failing).
pub fn sort_command<V: Clone, E>(
    job: &mut CommandJob<V>,
    mut cmp: impl FnMut(&V, &V) -> Result<i32, E>,
) -> Result<(), E> {
    let increasing = job.increasing;
    merge_sort(&mut job.items, increasing, &mut cmp)?;
    if job.unique {
        // `-unique` equivalence is the comparator's (not bytewise); the *last* of
        // an equal run is kept (C's `MergeLists` keeps the right element).
        let mut deduped: Vec<(usize, V)> = Vec::with_capacity(job.items.len());
        for it in job.items.drain(..) {
            if let Some(prev) = deduped.last()
                && cmp(&prev.1, &it.1)? == 0
            {
                deduped.pop();
            }
            deduped.push(it);
        }
        job.items = deduped;
    }
    Ok(())
}

/// Stable recursive merge sort driven by `cmp`, which is reentrant: the
/// comparator runs arbitrary Tcl, so a plain `sort_by` won't do.
fn merge_sort<V: Clone, E>(
    a: &mut [(usize, V)],
    increasing: bool,
    cmp: &mut impl FnMut(&V, &V) -> Result<i32, E>,
) -> Result<(), E> {
    let n = a.len();
    if n <= 1 {
        return Ok(());
    }
    let mid = n / 2;
    let mut left = a[..mid].to_vec();
    let mut right = a[mid..].to_vec();
    merge_sort(&mut left, increasing, cmp)?;
    merge_sort(&mut right, increasing, cmp)?;
    let (mut li, mut ri, mut k) = (0usize, 0usize, 0usize);
    while li < left.len() && ri < right.len() {
        // Stable: take from left unless right strictly precedes it.
        let ord = cmp(&left[li].1, &right[ri].1)?;
        let take_left = if increasing { ord <= 0 } else { ord >= 0 };
        if take_left {
            a[k] = left[li].clone();
            li += 1;
        } else {
            a[k] = right[ri].clone();
            ri += 1;
        }
        k += 1;
    }
    while li < left.len() {
        a[k] = left[li].clone();
        li += 1;
        k += 1;
    }
    while ri < right.len() {
        a[k] = right[ri].clone();
        ri += 1;
        k += 1;
    }
    Ok(())
}

/// Build the result list after a `-command` sort.
#[must_use]
pub fn build_command<O: ValueOps>(ops: &mut O, job: &CommandJob<O::Value>) -> O::Value {
    let bases: Vec<usize> = job.items.iter().map(|(b, _)| *b).collect();
    build_result(ops, &bases, &job.elems, job.group, job.indices_out)
}

/// Build the output list from the sorted group `bases`: `-indices` emits each
/// element's position, `-stride` emits whole groups, otherwise the elements.
fn build_result<O: ValueOps>(
    ops: &mut O,
    bases: &[usize],
    elems: &[O::Value],
    group: usize,
    indices_out: bool,
) -> O::Value {
    let mut out: Vec<O::Value> = Vec::with_capacity(bases.len() * group);
    for &base in bases {
        for j in 0..group {
            if indices_out {
                out.push(ops.new_int(i64::try_from(base + j).unwrap_or(i64::MAX)));
            } else {
                out.push(elems[base + j].clone());
            }
        }
    }
    ops.new_list(out)
}

fn split_index(arg: &[u8]) -> Result<Vec<Vec<u8>>, LsortError> {
    let Ok(s) = core::str::from_utf8(arg) else {
        return Err(LsortError::msg("invalid index"));
    };
    split_list(s)
        .map(|elems| {
            elems
                .into_iter()
                .map(|e| e.into_owned().into_bytes())
                .collect()
        })
        .map_err(|e| LsortError::msg(e.message().to_string()))
}

/// `"-index" option must be followed by list index` — C names the canonical
/// option even when the user abbreviated it.
fn needs_value(opt: &[u8], what: &[u8]) -> LsortError {
    let mut m = b"\"".to_vec();
    m.extend_from_slice(opt);
    m.extend_from_slice(b"\" option must be followed by ");
    m.extend_from_slice(what);
    LsortError::msg(m)
}
