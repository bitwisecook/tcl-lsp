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

//! `array` ensemble cores — the *read-side* + `unset` of the `array` command,
//! shared once over [`VarStore`] (and its [`array_keys`](VarStore::array_keys)
//! enumeration rung) + [`ValueOps`].
//!
//! `array exists`/`size`/`names`/`get`/`unset` are value→value-ish reads over the
//! variable store, so they live here. `array set`'s element store fires a write
//! trace **per element** that must fail the command (C's `Tcl_ArraySetCmd`), and
//! the contract's [`VarStore::set_elem`] is storage-only (it discards the trace
//! outcome) — so, exactly like `incr`/`append`, the `set` store stays in each
//! adapter. `array default` (TIP 508) and `array for` (a Family-B iteration with
//! an eval body) likewise stay per-adapter; this core returns `None` for anything
//! it does not handle, so the caller falls back (and owns the unknown-subcommand
//! message, whose option list differs per runtime).
//!
//! `array unset a` with no pattern removes the **whole array** — not
//! iterate-and-unset over each element, which would leave an empty array
//! behind.
//!
//! Semantics follow tclsh 9.0.

use tcl_runtime_api::{
    ArrayElementRead, ArrayInvalidation, ArrayReadMiss, ArrayTarget, Frames, VarStore,
    VarUnsetError,
};
use tcl_syntax::glob::utf_case_match_in;
use tcl_syntax::value::ValueOps;

use crate::error::{CmdError, VarLookup, VarMiss, VarOp};

pub mod search;

/// Resolve TIP 508's inner option, whose order in diagnostics is set by
/// `ArrayDefaultCmd` in Tcl's variable implementation.
///
/// # Errors
///
/// A bad or ambiguous option uses Tcl's option lookup diagnostic.
pub fn default_option(word: &[u8]) -> Result<&'static str, CmdError> {
    const OPTIONS: crate::prefix::OptionTable<'static> =
        crate::prefix::OptionTable::abbreviating("option", &["get", "set", "exists", "unset"]);
    OPTIONS
        .index_of_cmd(word)
        .map(|index| OPTIONS.names()[index])
}

/// Dispatch an `array` subcommand handled by the shared core. `rest` is the
/// arguments after the subcommand (`rest[0]` is the array name). Returns `None`
/// for `set`/`default`/`for` and any unknown subcommand, letting the adapter
/// handle them. Handled commands return [`ArrayCommandResult`] rather than the
/// bare value so callers cannot silently discard retained read metadata.
///
/// ```compile_fail
/// # use tcl_runtime_api::{Frames, VarStore};
/// # use tcl_syntax::value::ValueOps;
/// fn lossy<O, V>(ops: &mut O, sub: &str, rest: &[V]) -> V
/// where
///     O: ValueOps<Value = V> + VarStore<Value = V> + Frames,
///     V: Clone,
/// {
///     tcl_cmd_core::array::dispatch(ops, sub, rest)
///         .expect("handled")
///         .expect("success")
/// }
/// ```
pub fn dispatch<O, V>(
    ops: &mut O,
    sub: &str,
    rest: &[V],
) -> Option<Result<ArrayCommandResult<V>, CmdError>>
where
    O: ValueOps<Value = V> + VarStore<Value = V> + Frames,
    V: Clone,
{
    dispatch_at(ops, sub, rest, None)
}

/// A shared `array` result plus any options retained by swallowed element
/// reads. Most subcommands carry no options; keeping the exceptional metadata
/// here lets both runtime adapters construct their native completion without
/// moving command assembly out of this shared owner.
#[derive(Debug, Clone)]
pub struct ArrayCommandResult<V> {
    /// The ordinary Tcl result value.
    pub value: V,
    /// Metadata from the last failed candidate read, if any.
    pub read_miss: Option<ArrayReadMiss>,
}

impl<V> ArrayCommandResult<V> {
    fn plain(value: V) -> Self {
        Self {
            value,
            read_miss: None,
        }
    }
}

/// [`dispatch`] with an array target located before the operation trace fired.
/// Tcl retains that cell for existence/key enumeration, while value reads and
/// whole-array mutation deliberately continue through the live spelling.
pub fn dispatch_at<O, V>(
    ops: &mut O,
    sub: &str,
    rest: &[V],
    located: Option<&ArrayTarget>,
) -> Option<Result<ArrayCommandResult<V>, CmdError>>
where
    O: ValueOps<Value = V> + VarStore<Value = V> + Frames,
    V: Clone,
{
    match sub {
        "exists" => Some(match rest {
            [n] => {
                let name = ops.as_str(n);
                let target = locate(ops, &name, located);
                Ok(ArrayCommandResult::plain(
                    ops.new_bool(ops.array_keys_at(&target).is_some()),
                ))
            }
            _ => Err(CmdError::wrong_args("array exists arrayName")),
        }),
        "size" => Some(match rest {
            [n] => {
                let name = ops.as_str(n);
                let target = locate(ops, &name, located);
                let count = ops.array_keys_at(&target).map_or(0, |k| k.len());
                Ok(ArrayCommandResult::plain(
                    ops.new_int(i64::try_from(count).unwrap_or(i64::MAX)),
                ))
            }
            _ => Err(CmdError::wrong_args("array size arrayName")),
        }),
        "names" => Some(match rest {
            [n] => Ok(ArrayCommandResult::plain(names(ops, n, None, located))),
            [n, p] => Ok(ArrayCommandResult::plain(names(ops, n, Some(p), located))),
            _ => Err(CmdError::wrong_args("array names arrayName ?pattern?")),
        }),
        "get" => Some(match rest {
            [n] => get(ops, n, None, located),
            [n, p] => get(ops, n, Some(p), located),
            _ => Err(CmdError::wrong_args("array get arrayName ?pattern?")),
        }),
        "unset" => Some(match rest {
            [n] => unset(ops, n, None, located).map(ArrayCommandResult::plain),
            [n, p] => unset(ops, n, Some(p), located).map(ArrayCommandResult::plain),
            _ => Err(CmdError::wrong_args("array unset arrayName ?pattern?")),
        }),
        _ => None,
    }
}

fn locate<O: VarStore + Frames>(ops: &O, name: &str, located: Option<&ArrayTarget>) -> ArrayTarget {
    located
        .cloned()
        .unwrap_or_else(|| ops.array_target(Frames::current(ops), name))
}

/// `array names arrayName ?pattern?` — element names (glob-filtered).
fn names<O, V>(ops: &mut O, name: &V, pattern: Option<&V>, located: Option<&ArrayTarget>) -> V
where
    O: ValueOps<Value = V> + VarStore<Value = V> + Frames,
{
    let name = ops.as_str(name);
    let pattern = pattern.map(|p| ops.as_str(p).to_string());
    let model = ops.string_character_model();
    let target = locate(ops, &name, located);
    let keys = ops.array_keys_at(&target).unwrap_or_default();
    let items: Vec<V> = keys
        .iter()
        .filter(|k| {
            pattern
                .as_deref()
                .is_none_or(|p| utf_case_match_in(p, k, false, model))
        })
        .map(|k| ops.new_str(k))
        .collect();
    ops.new_list(items)
}

/// `array get arrayName ?pattern?` — a flat `key value …` list (glob-filtered on
/// the key).
fn get<O, V>(
    ops: &mut O,
    name: &V,
    pattern: Option<&V>,
    located: Option<&ArrayTarget>,
) -> Result<ArrayCommandResult<V>, CmdError>
where
    O: ValueOps<Value = V> + VarStore<Value = V> + Frames,
    V: Clone,
{
    let name = ops.as_str(name);
    let pattern = pattern.map(|p| ops.as_str(p).to_string());
    let model = ops.string_character_model();
    let target = locate(ops, &name, located);
    let keys = ops.array_keys_at(&target).unwrap_or_default();
    let mut items: Vec<V> = Vec::with_capacity(keys.len() * 2);
    let mut pinned = Vec::with_capacity(keys.len());
    let mut read_miss = None;
    for k in &keys {
        if pattern
            .as_deref()
            .is_some_and(|p| !utf_case_match_in(p, k, false, model))
        {
            continue;
        }
        match ops.array_read_elem_at(&target, k) {
            ArrayElementRead::Value(value) => {
                // `array_read_elem_at` returns a transiently-owned handle: it
                // has to acquire that hold before releasing its selected cell,
                // closing the raw-pointer handoff gap. `new_list` takes its own
                // ownership before the holds are released below.
                pinned.push(value.clone());
                items.push(ops.new_str(k));
                items.push(value);
            }
            ArrayElementRead::Missing(miss) => {
                read_miss = Some(
                    read_miss.map_or(miss.clone(), |prior: ArrayReadMiss| prior.followed_by(miss)),
                );
            }
            ArrayElementRead::TraceError(failure) => {
                for value in &pinned {
                    ops.unpin_value(value);
                }
                let (message, code, info, line) = failure.into_parts();
                return Err(CmdError::with_error_details(
                    message,
                    String::from_utf8_lossy(&code),
                    info,
                    line,
                ));
            }
            ArrayElementRead::ArrayInvalidated(invalidation) => {
                for value in &pinned {
                    ops.unpin_value(value);
                }
                let miss = match invalidation {
                    ArrayInvalidation::Unset => VarMiss::Undefined,
                    ArrayInvalidation::Retyped => VarMiss::NoSuchElement,
                };
                return Err(CmdError::variable(
                    VarOp::Read,
                    &name,
                    Some(k.as_str()),
                    miss,
                    VarLookup::Name,
                ));
            }
        }
    }
    let value = ops.new_list(items);
    for candidate in &pinned {
        ops.unpin_value(candidate);
    }
    Ok(ArrayCommandResult { value, read_miss })
}

/// `array unset arrayName ?pattern?` — remove matching elements, or (no pattern)
/// the whole array.
fn unset<O, V>(
    ops: &mut O,
    name: &V,
    pattern: Option<&V>,
    located: Option<&ArrayTarget>,
) -> Result<V, CmdError>
where
    O: ValueOps<Value = V> + VarStore<Value = V> + Frames,
{
    let here = Frames::current(ops);
    let name = ops.as_str(name);
    // A confined engine refuses the removal before anything goes, whether a
    // pattern names elements or the whole array is removed.
    if ops.unset_confined(here, &name) {
        return Err(CmdError::with_error_code(
            format!("can't unset \"{name}\": stores are confined to the activation"),
            "TCL UNSET VARNAME",
        ));
    }
    match pattern.map(|p| ops.as_str(p).to_string()) {
        // No pattern: remove the whole array variable (ignore "didn't exist").
        None => {
            let target = locate(ops, &name, located);
            if ops.array_keys_at(&target).is_some() {
                ops.unset_command(here, &name)
                    .map_err(|error| match error {
                        VarUnsetError::IsConstant => CmdError::variable(
                            VarOp::Unset,
                            &name,
                            None,
                            VarMiss::Constant,
                            VarLookup::Name,
                        ),
                    })?;
            }
        }
        Some(pattern) => {
            let model = ops.string_character_model();
            let target = locate(ops, &name, located);
            for k in ops.array_keys_at(&target).unwrap_or_default() {
                if utf_case_match_in(&pattern, &k, false, model) {
                    ops.unset_elem_at(&target, &k);
                }
            }
        }
    }
    Ok(ops.empty())
}
