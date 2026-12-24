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

use tcl_dialect::TclVersion;
use tcl_runtime_api::{
    ArrayElementRead, ArrayInvalidation, ArrayReadMiss, ArrayTarget, Frames, VarStore,
    VarUnsetError,
};
use tcl_syntax::glob::utf_case_match_in;
use tcl_syntax::value::ValueOps;

use crate::error::{CmdError, VarLookup, VarMiss, VarOp};
use crate::prefix::OptionTable;
use crate::regex::{RegexEngine, RegexFlags, RegexpPrecision, compile_error, decode_utf8};

pub mod search;

/// Resolve TIP 508's inner option, whose order in diagnostics is set by
/// `ArrayDefaultCmd` in Tcl's variable implementation.
///
/// # Errors
///
/// A bad or ambiguous option uses Tcl's option lookup diagnostic.
pub fn default_option(word: &[u8]) -> Result<&'static str, CmdError> {
    const OPTIONS: OptionTable<'static> =
        OptionTable::abbreviating("option", &["get", "set", "exists", "unset"]);
    OPTIONS
        .index_of_cmd(word)
        .map(|index| OPTIONS.names()[index])
}

/// Tcl 8.4 and 8.5 run the array trace before a member checks its argument
/// count.
#[must_use]
pub fn traces_before_arity(release: TclVersion) -> bool {
    !release.has_array_ensemble()
}

/// The message and code of an `array set` whose target cannot be an array,
/// raised before the list is read, or `None` when it can. `namespace_exists`
/// says whether the namespace a variable name would live in exists. A compiled
/// command `linked` the variable to a local first, unless its list is empty.
#[must_use]
pub fn set_target_error_bytes(
    name: &[u8],
    linked: bool,
    release: TclVersion,
    namespace_exists: impl FnOnce(&[u8]) -> bool,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let element = tcl_syntax::naming::split_element_ref_bytes(name);
    let base = element.map_or(name, |(base, _)| base);
    // Tcl 8.4 rejects an element name without looking its array up.
    let unresolved = element.is_some() && release < TclVersion::V8_5;
    let (base, key, miss) = if !unresolved && !namespace_exists(base) {
        (base, element.map(|(_, key)| key), VarMiss::ParentNamespace)
    } else if element.is_some() {
        (name, None, VarMiss::NotArray)
    } else {
        return None;
    };
    let (mut message, code) =
        CmdError::variable_bytes(VarOp::Set, base, key, miss, VarLookup::Name);
    if linked && element.is_none() {
        message.splice(..b"can't set".len(), *b"can't access");
    }
    Some((message, code))
}

/// [`set_target_error_bytes`] for a name that is text.
#[must_use]
pub fn set_target_error(
    name: &str,
    linked: bool,
    release: TclVersion,
    namespace_exists: impl FnOnce(&str) -> bool,
) -> Option<CmdError> {
    let base = tcl_syntax::naming::split_element_ref(name).map_or(name, |(base, _)| base);
    let (message, code) =
        set_target_error_bytes(name.as_bytes(), linked, release, |_| namespace_exists(base))?;
    let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
    Some(CmdError::with_error_code(text(message), text(code)))
}

/// The operands C prints after the command words of an `array` member called
/// with `count` arguments, or `None` when `release` accepts that many.
#[must_use]
pub fn arity_error(member: &str, count: usize, release: TclVersion) -> Option<&'static str> {
    let (least, most) = match member {
        // Tcl 8.4 and 8.5 ignore surplus arguments.
        "statistics" if release < TclVersion::V8_6 => (1, usize::MAX),
        "exists" | "size" | "startsearch" | "statistics" => (1, 1),
        "names" => (1, 3),
        "get" | "unset" => (1, 2),
        "set" | "anymore" | "donesearch" | "nextelement" => (2, 2),
        "for" => (3, 3),
        "default" => (2, 3),
        _ => return None,
    };
    (!(least..=most).contains(&count)).then(|| operands(member))
}

fn operands(member: &str) -> &'static str {
    match member {
        "names" => "arrayName ?mode? ?pattern?",
        "get" | "unset" => "arrayName ?pattern?",
        "set" => "arrayName list",
        "anymore" | "donesearch" | "nextelement" => "arrayName searchId",
        "for" => "{key value} arrayName script",
        "default" => "option arrayName ?value?",
        _ => "arrayName",
    }
}

/// As [`arity_error`] for the resolved `option` of `array default`, which C
/// checks after the array trace. `values` counts the words after the name.
#[must_use]
pub fn default_arity_error(option: &str, values: usize) -> Option<&'static str> {
    match option {
        "set" => (values != 1).then_some("set arrayName value"),
        "get" => (values != 0).then_some("get arrayName"),
        "exists" => (values != 0).then_some("exists arrayName"),
        _ => (values != 0).then_some("unset arrayName"),
    }
}

/// The argument-count error of an `array` member the script called as
/// `invoked`, such as `array set` or `::tcl::array::set`.
#[must_use]
pub fn wrong_args(invoked: &str, operands: &str) -> CmdError {
    CmdError::wrong_args(&format!("{invoked} {operands}"))
}

/// The index in `members` of the member word of `array`, called as `invoked` with `args` after
/// it. `array` is an ensemble from Tcl 8.6 and an option table before.
///
/// # Errors
///
/// The release's argument-count or lookup error.
pub fn resolve_member<T: AsRef<[u8]>>(
    members: &[T],
    invoked: &str,
    word: Option<&[u8]>,
    args: usize,
    release: TclVersion,
) -> Result<usize, CmdError> {
    if !release.has_array_ensemble() {
        return match word {
            Some(word) if args >= 2 => {
                OptionTable::abbreviating("option", members).index_of_in(word, release)
            }
            _ => Err(wrong_args(invoked, "option arrayName ?arg ...?")),
        };
    }
    let Some(word) = word else {
        return Err(wrong_args(invoked, "subcommand ?arg ...?"));
    };
    crate::ensemble::resolve_subcommand(members, word, true).ok_or_else(|| {
        let message =
            crate::ensemble::unknown_subcommand_message(members, word, true, b"::tcl::array");
        CmdError::with_error_code(
            String::from_utf8_lossy(&message).into_owned(),
            tcl_syntax::list::join_list([
                "TCL",
                "LOOKUP",
                "SUBCOMMAND",
                &String::from_utf8_lossy(word),
            ]),
        )
    })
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
/// # use tcl_cmd_core::regex::RegexEngine;
/// # use tcl_dialect::TclVersion;
/// fn lossy<O, V, E>(ops: &mut O, sub: &str, rest: &[V]) -> V
/// where
///     O: ValueOps<Value = V> + VarStore<Value = V> + Frames,
///     V: Clone,
///     E: RegexEngine,
/// {
///     tcl_cmd_core::array::dispatch::<O, V, E>(ops, sub, rest, TclVersion::V9_0)
///         .expect("handled")
///         .expect("success")
/// }
/// ```
pub fn dispatch<O, V, E>(
    ops: &mut O,
    sub: &str,
    rest: &[V],
    release: TclVersion,
) -> Option<Result<ArrayCommandResult<V>, CmdError>>
where
    O: ValueOps<Value = V> + VarStore<Value = V> + Frames,
    V: Clone,
    E: RegexEngine,
{
    dispatch_at::<O, V, E>(ops, sub, rest, None, release)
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
pub fn dispatch_at<O, V, E>(
    ops: &mut O,
    sub: &str,
    rest: &[V],
    located: Option<&ArrayTarget>,
    release: TclVersion,
) -> Option<Result<ArrayCommandResult<V>, CmdError>>
where
    O: ValueOps<Value = V> + VarStore<Value = V> + Frames,
    V: Clone,
    E: RegexEngine,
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
            _ => Err(wrong_args("array exists", operands(sub))),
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
            _ => Err(wrong_args("array size", operands(sub))),
        }),
        "names" => Some(match rest {
            [n] => names::<O, V, E>(ops, n, None, None, located, release),
            [n, p] => names::<O, V, E>(ops, n, None, Some(p), located, release),
            [n, mode, p] => names::<O, V, E>(ops, n, Some(mode), Some(p), located, release),
            _ => Err(wrong_args("array names", operands(sub))),
        }),
        "get" => Some(match rest {
            [n] => get(ops, n, None, located),
            [n, p] => get(ops, n, Some(p), located),
            _ => Err(wrong_args("array get", operands(sub))),
        }),
        "unset" => Some(match rest {
            [n] => unset(ops, n, None, located).map(ArrayCommandResult::plain),
            [n, p] => unset(ops, n, Some(p), located).map(ArrayCommandResult::plain),
            _ => Err(wrong_args("array unset", operands(sub))),
        }),
        _ => None,
    }
}

fn locate<O: VarStore + Frames>(ops: &O, name: &str, located: Option<&ArrayTarget>) -> ArrayTarget {
    located
        .cloned()
        .unwrap_or_else(|| ops.array_target(Frames::current(ops), name))
}

/// `array names arrayName ?mode? ?pattern?` — the element names the pattern
/// selects, a glob unless `mode` says otherwise.
fn names<O, V, E>(
    ops: &mut O,
    name: &V,
    mode: Option<&V>,
    pattern: Option<&V>,
    located: Option<&ArrayTarget>,
    release: TclVersion,
) -> Result<ArrayCommandResult<V>, CmdError>
where
    O: ValueOps<Value = V> + VarStore<Value = V> + Frames,
    E: RegexEngine,
{
    const MODES: OptionTable<'static> =
        OptionTable::abbreviating("option", &["-exact", "-glob", "-regexp"]);
    let name = ops.as_str(name);
    let target = locate(ops, &name, located);
    let keys = ops.array_keys_at(&target);
    // Before 8.6 a variable that is no array answers before the mode is read.
    if keys.is_none() && !release.has_array_ensemble() {
        return Ok(ArrayCommandResult::plain(ops.empty()));
    }
    let mode = mode
        .map(|mode| MODES.index_of_in(ops.as_str(mode).as_bytes(), release))
        .transpose()?
        .map_or("-glob", |index| MODES.names()[index]);
    let mut keys = keys.unwrap_or_default();
    if let Some(pattern) = pattern {
        let pattern = ops.as_str(pattern).to_string();
        match mode {
            "-exact" => keys.retain(|key| *key == pattern),
            "-regexp" => keys = matching_keys::<E>(keys, &pattern, release)?,
            _ => {
                let model = ops.string_character_model();
                keys.retain(|key| utf_case_match_in(&pattern, key, false, model));
            }
        }
    }
    let items: Vec<V> = keys.iter().map(|key| ops.new_str(key)).collect();
    Ok(ArrayCommandResult::plain(ops.new_list(items)))
}

/// The `keys` the regular expression `pattern` matches. C compiles it at the
/// first element, so an empty array accepts any pattern.
fn matching_keys<E: RegexEngine>(
    keys: Vec<String>,
    pattern: &str,
    release: TclVersion,
) -> Result<Vec<String>, CmdError> {
    if keys.is_empty() {
        return Ok(keys);
    }
    let mut regex = E::compile(pattern.as_bytes(), RegexFlags::for_release(release))
        .map_err(|detail| compile_error(release, &detail))?;
    let mut matched = Vec::new();
    for key in keys {
        let (subject, _) = decode_utf8(key.as_bytes());
        match E::exec(&mut regex, &subject, 0, false) {
            RegexpPrecision::Exact { .. } => matched.push(key),
            RegexpPrecision::NoMatch => {}
            RegexpPrecision::Declined(decline) => return Err(decline.into_error().into()),
        }
    }
    Ok(matched)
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
